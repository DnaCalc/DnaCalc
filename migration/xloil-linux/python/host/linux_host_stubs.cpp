// dc-vengg: what xlOil-COM, xlOil-Dynamic/LocalFunctions, the DLL plugin loader and the Windows-only parts of
// xlOil_Python (PyRtd, PySource) provide on Windows. Off Windows each is either a defined no-op or
// throws "not available here" (NotAvailableHere until the in-process COM ABI, dc-17spk.14, exists).
#include <xloil/Events.h>
#include <xloil/AppObjects.h>
#include <xloil/ExcelThread.h>
#include <xloil/RtdServer.h>
#include <xloil/Interface.h>
#include <xloil/Throw.h>
#include <xlOil/Loaders/AddinLoader.h>
#include <xlOil/Loaders/PluginLoader.h>
#include <xlOil-Dynamic/LocalFunctions.h>
#include <xlOilHelpers/Settings.h>
#include "PyRtd.h"
#include "PySource.h"
#include <stdexcept>

#define NOT_HERE(what) XLO_THROW("{0} is not available on Linux", what)

namespace xloil
{
  namespace Event
  {
    XLOIL_DEFINE_EVENT(AutoClose);
    XLOIL_DEFINE_EVENT(ComAddinsUpdate);
    XLOIL_DEFINE_EVENT(NewWorkbook);
    XLOIL_DEFINE_EVENT(SheetActivate);
    XLOIL_DEFINE_EVENT(SheetBeforeDoubleClick);
    XLOIL_DEFINE_EVENT(SheetBeforeRightClick);
    XLOIL_DEFINE_EVENT(SheetCalculate);
    XLOIL_DEFINE_EVENT(SheetChange);
    XLOIL_DEFINE_EVENT(SheetDeactivate);
    XLOIL_DEFINE_EVENT(SheetSelectionChange);
    XLOIL_DEFINE_EVENT(WorkbookActivate);
    XLOIL_DEFINE_EVENT(WorkbookAddinInstall);
    XLOIL_DEFINE_EVENT(WorkbookAddinUninstall);
    XLOIL_DEFINE_EVENT(WorkbookAfterClose);
    XLOIL_DEFINE_EVENT(WorkbookAfterSave);
    XLOIL_DEFINE_EVENT(WorkbookBeforeClose);
    XLOIL_DEFINE_EVENT(WorkbookBeforePrint);
    XLOIL_DEFINE_EVENT(WorkbookBeforeSave);
    XLOIL_DEFINE_EVENT(WorkbookDeactivate);
    XLOIL_DEFINE_EVENT(WorkbookNewSheet);
    XLOIL_DEFINE_EVENT(WorkbookOpen);
    XLOIL_DEFINE_EVENT(WorkbookRename);
    XLOIL_DEFINE_EVENT(XllAdd);
    XLOIL_DEFINE_EVENT(XllRemove);
  }

  InXllContext::InXllContext() {}
  InXllContext::~InXllContext() {}

  // xlfCaller answers with an error where there is no calling cell, and harms nothing.
  bool isCallerInfoSafe() { return true; }

  // No status bar off Windows: messages are dropped.
  void statusBarMsg(const std::wstring_view&, size_t) {}

  void registerLocalFuncs(
    std::map<std::wstring, std::shared_ptr<const LocalWorksheetFunc>>&, const wchar_t*,
    const std::vector<std::shared_ptr<const WorksheetFuncSpec>>&, const wchar_t*, const LocalFuncs)
  { NOT_HERE("Workbook-local functions"); }
  void clearLocalFunctions(std::map<std::wstring, std::shared_ptr<const LocalWorksheetFunc>>&) {}

  // Plugin loading and the Settings::plugins readers are in linux_plugins.cpp.
  const std::map<std::wstring, std::shared_ptr<AddinContext>>& currentAddinContexts()
  {
    static std::map<std::wstring, std::shared_ptr<AddinContext>> none;
    return none;
  }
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
    std::shared_ptr<const void> createWorkbookOpenHandler(const std::weak_ptr<PyAddin>&)
    { return std::shared_ptr<const void>(); }
  }
}

// Target of the generated stubs (gen_unavailable.py): what xlOil gives as COM objects is not available here.
extern "C" [[noreturn]] void xloilNotAvailable(const char* symbol)
{
  throw std::runtime_error(std::string("COM objects are not available on Linux (") + symbol + ")");
}

// The module named in xlfRegister must export xlAutoFree12 (FuncRegistry checks); results the stubs return are
// heap ExcelObj with xlbitDLLFree set, as in the Windows build.
extern "C" __attribute__((visibility("default"))) void xlAutoFree12(msxll::XLOPER12* p)
{
  if (!p) return;
  delete static_cast<xloil::ExcelObj*>(p);
}
