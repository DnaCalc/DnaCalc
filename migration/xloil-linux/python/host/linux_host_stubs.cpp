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
#include <thread>
#include <chrono>

#define NOT_HERE(what) XLO_THROW("{0} is not available on Linux", what)

namespace xloil
{
  namespace Event
  {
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

    // No file watcher off Windows: the event exists and is never fired.
    std::shared_ptr<DirectoryChangeEvent_t> DirectoryChange(const std::wstring&, const bool)
    {
      return std::make_shared<DirectoryChangeEvent_t>(L"DirectoryChange");
    }
  }

  InXllContext::InXllContext() {}
  InXllContext::~InXllContext() {}

  bool isMainThread() { return true; }

  // No status bar off Windows: messages are dropped.
  void statusBarMsg(const std::wstring_view&, size_t) {}

  namespace detail
  {
    // No Excel main thread to marshal to: run the function here, retrying as the caller asked.
    void runExcelThreadImpl(std::function<bool()>&& func, int, unsigned waitBeforeCall, unsigned waitBetweenRetries)
    {
      if (waitBeforeCall)
        std::this_thread::sleep_for(std::chrono::milliseconds(waitBeforeCall));
      for (int tries = 0; tries < 100 && !func(); ++tries)
        std::this_thread::sleep_for(std::chrono::milliseconds(waitBetweenRetries ? waitBetweenRetries : 10));
    }
  }

  Application& thisApp() { NOT_HERE("The Excel Application object"); }
  bool Application::setEnableEvents(bool) { return false; }
  void detail::UnknownObject::init(IUnknown*, bool) { NOT_HERE("COM"); }
  void detail::UnknownObject::release() {}
  size_t ExcelRange::nAreas() const { NOT_HERE("ExcelRange"); }
  std::shared_ptr<ExcelObj> rtdAsync(const std::shared_ptr<IRtdAsyncTask>&) { NOT_HERE("RTD"); }

  // ExcelRange (COM-backed): vtable anchor
  std::unique_ptr<Range> ExcelRange::range(int, int, int, int) const { NOT_HERE("ExcelRange"); }
  std::unique_ptr<Range> ExcelRange::trim() const { NOT_HERE("ExcelRange"); }
  std::tuple<Range::row_t, Range::col_t> ExcelRange::shape() const { NOT_HERE("ExcelRange"); }
  std::tuple<Range::row_t, Range::col_t, Range::row_t, Range::col_t> ExcelRange::bounds() const { NOT_HERE("ExcelRange"); }
  std::wstring ExcelRange::address(AddressStyle) const { NOT_HERE("ExcelRange"); }
  ExcelObj ExcelRange::value() const { NOT_HERE("ExcelRange"); }
  ExcelObj ExcelRange::value(row_t, col_t) const { NOT_HERE("ExcelRange"); }
  void ExcelRange::set(const ExcelObj&) { NOT_HERE("ExcelRange"); }
  ExcelObj ExcelRange::formula() const { NOT_HERE("ExcelRange"); }
  std::optional<bool> ExcelRange::hasFormula() const { NOT_HERE("ExcelRange"); }
  void ExcelRange::clear() { NOT_HERE("ExcelRange"); }

  void registerLocalFuncs(
    std::map<std::wstring, std::shared_ptr<const LocalWorksheetFunc>>&, const wchar_t*,
    const std::vector<std::shared_ptr<const WorksheetFuncSpec>>&, const wchar_t*, const LocalFuncs)
  { NOT_HERE("Workbook-local functions"); }
  void clearLocalFunctions(std::map<std::wstring, std::shared_ptr<const LocalWorksheetFunc>>&) {}

  // Plugins are not loaded through settings files off Windows; a host calls xloil_python_init directly.
  bool loadPluginForAddin(AddinContext&, const std::wstring&) noexcept { return false; }
  bool detachPluginForAddin(AddinContext&, const std::wstring&) noexcept { return false; }
  const std::map<std::wstring, std::shared_ptr<AddinContext>>& currentAddinContexts()
  {
    static std::map<std::wstring, std::shared_ptr<AddinContext>> none;
    return none;
  }
  namespace Settings
  {
    std::vector<std::wstring> plugins(const toml::view_node&) { return {}; }
    std::wstring pluginSearchPattern(const toml::view_node&) { return {}; }
  }

  namespace Python
  {
    bool unloadModule(const pybind11::handle&) { return false; }
    std::shared_ptr<const void> createWorkbookOpenHandler(const std::weak_ptr<PyAddin>&)
    { return std::shared_ptr<const void>(); }
  }
}

// Target of the generated stubs (gen_unavailable.py): the COM-backed Excel object model is not available here.
extern "C" [[noreturn]] void xloilNotAvailable(const char* symbol)
{
  throw std::runtime_error(std::string("The Excel object model is not available on Linux (") + symbol + ")");
}

// The module named in xlfRegister must export xlAutoFree12 (FuncRegistry checks); results the stubs return are
// heap ExcelObj with xlbitDLLFree set, as in the Windows build.
extern "C" __attribute__((visibility("default"))) void xlAutoFree12(msxll::XLOPER12* p)
{
  if (!p) return;
  delete static_cast<xloil::ExcelObj*>(p);
}
