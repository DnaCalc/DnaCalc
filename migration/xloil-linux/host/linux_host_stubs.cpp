// dc-vengg: what xlOil-COM and the DLL plugin loader provide on Windows. Off Windows each is
// either a defined no-op or works in another way, as its comment says.
#include <xloil/Events.h>
#include <xloil/AppObjects.h>
#include <xloil/HostObject.h>
#include <xloil/ExcelThread.h>
#include <xloil/RtdServer.h>
#include <xloil/Interface.h>
#include <xloil/Throw.h>
#include <xlOil/Loaders/AddinLoader.h>
#include <xlOil/Loaders/PluginLoader.h>
#include <xloil-XLL/FuncRegistry.h>
#include <xlOilHelpers/Settings.h>
#include <stdexcept>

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

  void statusBarMsg(const std::wstring_view& msg, size_t timeout)
  {
    if (!msg.empty())
      runExcelThread([msg = std::wstring(msg)] { HostObject(thisApp()).put(L"StatusBar", ExcelObj(msg)); });
    if (timeout > 0)
      runExcelThread([] { HostObject(thisApp()).put(L"StatusBar", ExcelObj(false)); }, ExcelRunQueue::COM_API, (unsigned)timeout);
  }

}

// The module named in xlfRegister must export xlAutoFree12 (FuncRegistry checks); results the stubs return are
// heap ExcelObj with xlbitDLLFree set, as in the Windows build.
extern "C" __attribute__((visibility("default"))) void xlAutoFree12(msxll::XLOPER12* p)
{
  if (!p) return;
  delete static_cast<xloil::ExcelObj*>(p);
}
