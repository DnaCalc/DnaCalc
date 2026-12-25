// The ribbon of Python add-ins (dc-gm23w). _host_ribbon.py makes it, and is asked here on the host's thread, in the macro of
// the XLL that the ribbon belongs to.
#include "PyCore.h"
#include <xloil/ExcelCall.h>
#include <xloil/Log.h>
#include <xloil/StringUtils.h>
#include <pybind11/pybind11.h>

namespace py = pybind11;

namespace xloil
{
  bool isMainThread();                                             // linux_thread.cpp
  std::string servingAddin();
  std::wstring addinMacro(const std::string& xll, const wchar_t* what);
  void ringMacro(const std::wstring& name);

  /// The XLL that the host runs now.
  std::string runningAddin()
  {
    const auto [name, status] = tryCallExcel(msxll::xlGetName);
    return status == 0 && name.isType(ExcelType::Str) ? utf16ToUtf8(name.toString()) : std::string();
  }

  /// The host took the ribbon of an XLL away with it.
  void closeRibbon(const std::string& xll)
  {
    if (!Py_IsInitialized()) return;
    py::gil_scoped_acquire getGil;
    try { py::module::import("xloil._host_ribbon").attr("_closed")(xll); }
    catch (const std::exception& e) { XLO_ERROR("The ribbon: {0}", e.what()); }
  }

  namespace Python
  {
    static int theBinder = addBinder([](py::module& mod)
    {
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

extern "C" __attribute__((visibility("default"))) short xloilRibbon()
{
  py::gil_scoped_acquire getGil;
  try { py::module::import("xloil._host_ribbon").attr("_serve")(xloil::runningAddin()); return 1; }
  catch (const std::exception& e) { XLO_ERROR("The ribbon: {0}", e.what()); return 0; }
}

/// The same as a posted macro, which the host gives a number.
extern "C" __attribute__((visibility("default"))) void xloilShowRibbon(double) { xloilRibbon(); }
