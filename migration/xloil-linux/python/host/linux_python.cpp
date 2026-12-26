// What the Python plugin has on Windows in PyCOM, PyRibbon and PySource, which are not built here.
#include "PyCore.h"
#include "PyAddin.h"
#include "PyCOM.h"
#include "PyHelpers.h"
#include "TypeConversion/BasicTypes.h"
#include "PyFunctionRegister.h"
#include "PyRtd.h"
#include "PySource.h"
#include <xloil/AppObjects.h>
#include <xloil/Events.h>
#include <xloil/HostObject.h>
#include <xloil/ExcelCall.h>
#include <xloil/Log.h>
#include <xloil/StringUtils.h>
#include <pybind11/pybind11.h>
#include <filesystem>

namespace py = pybind11;

namespace xloil
{
  bool isMainThread();                                             // linux_thread.cpp
  std::string servingAddin();
  std::wstring addinMacro(const std::string& xll, const wchar_t* what);
  void ringMacro(const std::wstring& name);
  std::string runningAddin();                                      // linux_ribbon.cpp
  void ribbonsAreServedBy(bool (*serve)(const std::string& xll, bool closed));

  namespace Python
  {
    // As in PySource.cpp, which is not built here: the module leaves sys.modules, and so the file runs again when it is
    // loaded again. Clearing its names ends its event handlers and servers.
    bool unloadModule(const pybind11::handle& module)
    {
      namespace py = pybind11;
      py::gil_scoped_acquire getGil;
      auto modules = py::reinterpret_borrow<py::dict>(PyImport_GetModuleDict());
      py::object name;
      for (auto [key, loaded] : modules)
        if (loaded.is(module)) name = py::reinterpret_borrow<py::object>(key);
      if (!name) return false;
      module.attr("__dict__").cast<py::dict>().clear();
      const bool removed = PyDict_DelItem(modules.ptr(), name.ptr()) == 0;
      module.dec_ref();
      return removed;
    }

    /// WorkbookModule in the settings: a workbook brings the Python file with its name with it.
    static void loadWorkbookModule(const std::weak_ptr<PyAddin>& addin, const std::filesystem::path& folder, const wchar_t* name, bool atOnce)
    {
      const auto context = addin.lock();
      std::error_code ec;
      if (!context || folder.empty()) return;
      const auto module = fsWide(folder / fsPath(context->getLocalModulePath(name)));
      XLO_DEBUG(L"The Python file of the workbook {} would be {}", name, module);
      if (!std::filesystem::exists(fsPath(module), ec)) return;
      FunctionRegistry::findOrAddModule(addin, module, name);
      context->importFile(module.c_str(), fsWide(folder / fsPath(name)).c_str(), !atOnce && context->useLoaderThread());
    }

    std::shared_ptr<const void> createWorkbookOpenHandler(const std::weak_ptr<PyAddin>& addin)
    {
      if (!addin.lock()->loadLocalModules()) return {};
      // On Windows the add-ins open first and hear of each workbook. Here the first one is there already, and its cells
      // may be calculated next, so its file is loaded at once.
      runExcelThread([addin] {
        for (const auto& book : thisApp().workbooks().list())
          loadWorkbookModule(addin, fsPath(book.path()), book.name().c_str(), true);
      }, ExcelRunQueue::ENQUEUE);
      return Event::WorkbookOpen().bind([addin](const wchar_t* folder, const wchar_t* name)
      {
        loadWorkbookModule(addin, *folder ? fsPath(folder) : std::filesystem::path(), name, false);
      });
    }

    // Excel's objects by the names of their members (dc-gm23w). On Windows to_com() gives an object of win32com or comtypes.
    // Here it is an object of _host_com.py, which asks the host through this.
    using xloil::detail::UnknownObject;
    static py::object wrapped(const UnknownObject& object)
    {
      return py::module::import("xloil._host_com").attr("ExcelObject")(HostObject(object), HostObject(object).className());
    }
    static UnknownObject held(IUnknown* pointer) { return UnknownObject(pointer); }
    py::object comToPy(Excel::_Application& p, const char*) { return wrapped(held(reinterpret_cast<IUnknown*>(&p))); }
    py::object comToPy(Excel::Window& p, const char*) { return wrapped(held(reinterpret_cast<IUnknown*>(&p))); }
    py::object comToPy(Excel::_Workbook& p, const char*) { return wrapped(held(reinterpret_cast<IUnknown*>(&p))); }
    py::object comToPy(Excel::_Worksheet& p, const char*) { return wrapped(held(reinterpret_cast<IUnknown*>(&p))); }
    py::object comToPy(Excel::Range& p, const char*) { return wrapped(held(reinterpret_cast<IUnknown*>(&p))); }

    static py::object ask(const HostObject& target, const std::wstring& member, const std::wstring& how, const py::list& given)
    {
      std::vector<HostObject::Argument> arguments;
      const auto day = py::module::import("datetime").attr("date");
      for (const auto& one : given)
        if (py::isinstance<HostObject>(one)) arguments.emplace_back(one.cast<HostObject>());
        else if (one.is(py::ellipsis())) arguments.push_back(HostObject::Missing());
        else
        {
          arguments.emplace_back(FromPyObj()(one.ptr()));
          arguments.back().date = py::isinstance(one, day);
        }
      HostObject::Answer answer;
      {
        // Another thread may need Python before the host answers.
        py::gil_scoped_release loose;
        answer = HostObject::ask(target.unknown(), member.c_str(), how.c_str(), arguments);
      }
      if (answer._object.valid()) return py::make_tuple(L"o", wrapped(answer._object));
      return py::make_tuple(answer._kind, PySteal(PyFromAny()(answer._value)));
    }

    // The ribbon of Python add-ins (dc-gm23w). _host_ribbon.py makes it, and is asked here on the host's thread, in the
    // macro of the XLL that the ribbon belongs to.
    static bool served(const std::string& xll, const bool closed)
    {
      if (!Py_IsInitialized()) return true;
      py::gil_scoped_acquire getGil;
      try
      {
        py::module::import("xloil._host_ribbon").attr(closed ? "_closed" : "_serve")(xll);
        return true;
      }
      catch (const std::exception& e) { XLO_ERROR("The ribbon: {0}", e.what()); return false; }
    }

    static int theBinder = addBinder([](py::module& mod)
    {
      ribbonsAreServedBy(&served);
      py::class_<HostObject>(mod, "_HostObject");
      mod.def("_host_ask", &ask);
      mod.def("insert_cell_image", [](py::args given, py::kwargs named)
      {
        return py::module::import("xloil._host_image").attr("insert_cell_image")(*given, **named);
      });
      mod.def("_host_thread", &isMainThread);
      mod.def("_ribbon_xll", [] {
        const auto running = isMainThread() ? runningAddin() : std::string();
        return addinMacro(running, L"").empty() ? servingAddin() : running;
      });
      mod.def("_ribbon_macro", [](const std::string& xll) { return addinMacro(xll, L"Ribbon"); });
      mod.def("_ring_ribbon", [](const std::string& xll) { ringMacro(addinMacro(xll, L"ShowRibbon")); });
    });
  }
}
