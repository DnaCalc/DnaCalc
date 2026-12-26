// xlOil's runExcelThread off Windows. Excel gets a window message for it; here the add-in registers one macro, and rings
// the host's doorbell (DnaCalcBindPostMacro, post_macro12 in crates/calc-xll-host/src/callbacks.rs) from any thread. The
// host then runs the macro on its own thread, where the C API and the Excel objects answer.
#include <xloil/ExcelCall.h>
#include <xloil/ExcelThread.h>
#include <xloil/Log.h>
#include <xloil/StringUtils.h>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <map>
#include <mutex>
#include <string>
#include <thread>

namespace xloil
{
  std::wstring macroName(const wchar_t* what);
  void listenAgain();  // linux_app.cpp
  void closeRibbon(const std::string& xll);  // linux_ribbon.cpp
}

namespace
{
  using Clock = std::chrono::steady_clock;
  struct Item { std::function<bool()> work; unsigned retry; };

  std::thread::id theMainThread;
  void (*thePost)(const char16_t*) = nullptr;

  /// The add-ins that are open, each with the number in the names of its macros. All share one queue, and the
  /// macros of the last one serve it: a host forgets an add-in's macros when it unloads that add-in.
  std::map<std::string, int> theAddins;
  std::atomic<int> theAddin = 0;            // 0: no macro is registered

  // They live as long as the process: the thread that waits for the next time is never joined.
  auto& theLock = *new std::mutex();
  auto& theQueueChanged = *new std::condition_variable();
  auto& theQueue = *new std::multimap<Clock::time_point, Item>();
  bool theBellRang = false;

  /// Rings when the first piece of work is due, and again only after the macro ran.
  void ringWhenDue()
  {
    std::unique_lock lock(theLock);
    for (;;)
    {
      if (theBellRang || theQueue.empty() || !theAddin)
        theQueueChanged.wait(lock);
      else if (const auto due = theQueue.begin()->first; due > Clock::now())
        theQueueChanged.wait_until(lock, due);
      else
      {
        theBellRang = true;
        thePost(reinterpret_cast<const char16_t*>(xloil::macroName(L"RunQueue").c_str()));
      }
    }
  }

  void add(Item&& item, unsigned wait)
  {
    std::lock_guard lock(theLock);
    static bool started = (std::thread(ringWhenDue).detach(), true);
    theQueue.emplace(Clock::now() + std::chrono::milliseconds(wait), std::move(item));
    // The host looks for macros to run as soon as an add-in is open, which the other thread may be too late for.
    if (!wait && theAddin && !theBellRang)
    {
      theBellRang = true;
      thePost(reinterpret_cast<const char16_t*>(xloil::macroName(L"RunQueue").c_str()));
    }
    theQueueChanged.notify_one();
  }
}

extern "C" __attribute__((visibility("default"))) void DnaCalcBindPostMacro(void (*post)(const char16_t*)) { thePost = post; }

extern "C" __attribute__((visibility("default"))) void xloilRunQueue(double)
{
  std::multimap<Clock::time_point, Item> due;
  {
    std::lock_guard lock(theLock);
    const auto now = Clock::now();
    while (!theQueue.empty() && theQueue.begin()->first <= now)
      due.insert(theQueue.extract(theQueue.begin()));
  }
  for (auto& [time, item] : due)
    if (!item.work())
      add(std::move(item), item.retry);
  std::lock_guard lock(theLock);
  theBellRang = false;
  theQueueChanged.notify_one();
}

namespace xloil
{
  /// The names begin with _, so the host's lists leave them out.
  std::wstring macroName(const wchar_t* what) { return L"_xlOil" + std::wstring(what) + std::to_wstring(theAddin); }

  /// The add-in whose macros serve the queue.
  std::string servingAddin()
  {
    std::lock_guard lock(theLock);
    for (const auto& [path, number] : theAddins) if (number == theAddin) return path;
    return {};
  }

  /// The name of a macro of this add-in, or nothing when the add-in isn't open.
  std::wstring addinMacro(const std::string& xll, const wchar_t* what)
  {
    std::lock_guard lock(theLock);
    const auto found = theAddins.find(xll);
    return found == theAddins.end() ? std::wstring() : L"_xlOil" + std::wstring(what) + std::to_wstring(found->second);
  }

  /// Let the host run a macro. From any thread.
  void ringMacro(const std::wstring& name)
  {
    if (thePost && !name.empty()) thePost(reinterpret_cast<const char16_t*>(name.c_str()));
  }

  /// `xllPath` is being opened, on the host's own thread.
  void openQueue(const std::string& xllPath)
  {
    static int count = 0;
    theMainThread = std::this_thread::get_id();
    theAddin = ++count;
    const auto [id, status] = tryCallExcel(msxll::xlfRegister, L"libxloil_host.so", L"xloilRunQueue", L">B",
      macroName(L"RunQueue"), L"value", 2);
    tryCallExcel(msxll::xlfRegister, L"libxloil_host.so", L"xloilTellEvents", L"I", macroName(L"TellEvents"), L"", 2);
    // Of the XLL itself, which finds them in this library, so that xlGetName names it in them.
    const auto xll = utf8ToUtf16(xllPath);
    tryCallExcel(msxll::xlfRegister, xll, L"xloilRibbon", L"I", macroName(L"Ribbon"), L"", 2);
    tryCallExcel(msxll::xlfRegister, xll, L"xloilShowRibbon", L">B", macroName(L"ShowRibbon"), L"value", 2);
    std::lock_guard lock(theLock);
    if (thePost && status == 0 && id.isType(ExcelType::Num)) theAddins[xllPath] = theAddin;
    else theAddin = 0;
  }

  void closeQueue(const std::string& xllPath)
  {
    const auto found = theAddins.find(xllPath);
    if (found == theAddins.end()) return;
    closeRibbon(xllPath);
    {
      std::lock_guard lock(theLock);
      const bool served = found->second == theAddin;
      theAddins.erase(found);
      if (!served) return;
      theAddin = theAddins.empty() ? 0 : theAddins.begin()->second;
      theBellRang = false;
      theQueueChanged.notify_one();
    }
    if (theAddin) listenAgain();
  }

  bool isMainThread() { return std::this_thread::get_id() == theMainThread; }

  namespace detail
  {
    void runExcelThreadImpl(std::function<bool()>&& func, int flags, unsigned waitBeforeCall, unsigned waitBetweenRetries)
    {
      const bool now = isMainThread() && !waitBeforeCall && !(flags & ExcelRunQueue::ENQUEUE);
      if ((now || !theAddin) && func()) return;
      if (theAddin && !(now && (flags & ExcelRunQueue::NO_RETRY)))
        add({ std::move(func), std::max(waitBetweenRetries, 10u) }, now ? waitBetweenRetries : waitBeforeCall);
    }
  }
}
