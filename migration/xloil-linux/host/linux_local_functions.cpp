// The functions of a file that belongs to a workbook. As on Windows, xlOil writes a VBA module into the workbook, whose functions call
// back into xlOil by `Declare ... Lib "xloil.dll"`, so that no other workbook has them (LocalFunctions.cpp, WorkbookScopeFunctions.cpp).
//
// That needs what the person has not always given: access to macro code, and a workbook whose macros run Unguarded. Without it
// the functions are the add-in's own while the workbook is open, and all workbooks see them.
#include <xloil/AppObjects.h>
#include <xloil/HostObject.h>
#include <xloil/Log.h>
#include <xloil-XLL/FuncRegistry.h>
#include <xlOil-Dynamic/LocalFunctions.h>
#include <dlfcn.h>
#include <filesystem>

extern "C" int localFunctionEntryPoint(const intptr_t*, struct tagVARIANT*, const struct tagVARIANT*);

namespace xloil
{
  namespace
  {
    auto& theFunctions()
    {
      static auto& all = *new std::map<intptr_t, std::shared_ptr<RegisteredWorksheetFunc>>();
      return all;
    }

    /// VBA's Declare finds `xloil.dll` as libxloil.so, once that is loaded. It is empty but for its need of libxloil_host.so, which has the function.
    bool loadEntryPoint()
    {
      static const bool loaded = [] {
        Dl_info own;
        if (!dladdr((void*)&localFunctionEntryPoint, &own) || !own.dli_fname) return false;
        const auto file = std::filesystem::path(own.dli_fname).parent_path() / "libxloil.so";
        if (dlopen(file.c_str(), RTLD_NOW)) return true;
        XLO_ERROR("Functions in workbooks: {}", dlerror());
        return false;
      }();
      return loaded;
    }
  }

  bool workbookRunsFunctions(const wchar_t* workbookName)
  {
    const auto workbook = thisApp().workbooks().get(workbookName);
    const bool runs = HostObject::ask(workbook, L"", L"runs", {}).value().get<bool>(false) && loadEntryPoint();
    if (!runs)
      XLO_INFO(L"The functions of {} are for all workbooks. To have them in it alone, allow access to macro code under Macro security "
        "and let the workbook's macros run Unguarded", workbookName);
    return runs;
  }
  void offerToAllWorkbooks(const std::shared_ptr<const WorksheetFuncSpec>& function)
  {
    if (auto registered = function->registerFunc()) theFunctions()[(intptr_t)function.get()] = registered;
    else XLO_ERROR(L"Registration failed for: {0}", function->name());
  }
  void withdrawFromAllWorkbooks(intptr_t registerId)
  {
    const auto found = theFunctions().find(registerId);
    if (found == theFunctions().end()) return;
    found->second->deregister();
    theFunctions().erase(found);
  }
}
