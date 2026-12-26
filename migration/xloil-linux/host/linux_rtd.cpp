// xlOil's RTD server off Windows: what RtdManager.cpp and RtdServerWorker.h do with COM, through DNA Calc's DnaCalcRtd*
// exports (crates/calc-xll-host/src/rtd.rs has their contract). A function calls xlfRtd with the server's ProgID and a
// topic; the host asks DnaCalcRtdCreate for that ProgID and drives the server as Excel drives an IRtdServer.
//
// As in the Windows build, a refresh names the topics and gives no values: the calling functions run again and read
// theirs from the server. Publishers are started and stopped on a thread of the server, because they take Python's lock
// and may call the server again.
#include <xlOil-COM/RtdManager.h>
#include <xloil/ExcelCall.h>
#include <xloil/ExcelObj.h>
#include <xloil/Log.h>
#include <xloil/RtdServer.h>
#include <atomic>
#include <condition_variable>
#include <ctime>
#include <functional>
#include <list>
#include <map>
#include <mutex>
#include <set>
#include <string>
#include <thread>
#include <vector>

using std::shared_ptr;
using std::wstring;

extern "C"
{
  struct DnaCalcRtdValue { int32_t vt; int32_t reserved; double number; const char16_t* text; int32_t length; int32_t reserved2; };
  typedef int32_t (*DnaCalcRtdSink)(void* context, int32_t status, int32_t topic, const DnaCalcRtdValue* value);
  struct DnaCalcRtdEvents
  {
    void* context;
    void (*update_notify)(void*);
    int32_t (*heartbeat_interval)(void*);
    int32_t (*set_heartbeat_interval)(void*, int32_t);
    void (*disconnect)(void*);
  };
}

namespace xloil
{
  namespace COM
  {
    class LinuxRtdServer;

    namespace
    {
      std::mutex theServersMutex;
      std::map<wstring, LinuxRtdServer*>& servers()
      {
        static std::map<wstring, LinuxRtdServer*> all;
        return all;
      }
    }

    class LinuxRtdServer : public IRtdServer
    {
      struct Topic
      {
        shared_ptr<IRtdPublisher> publisher;
        std::set<int32_t> subscribers;
        shared_ptr<const ExcelObj> value;
      };

      const wstring _progId;
      mutable std::mutex _mutex;
      std::map<wstring, Topic> _topics;
      std::map<int32_t, wstring> _connected;
      std::set<int32_t> _ready;
      std::list<shared_ptr<IRtdPublisher>> _ending;
      const DnaCalcRtdEvents* _events = nullptr;

      std::condition_variable _wake;
      std::list<std::function<void()>> _work;
      bool _quit = false;
      std::thread _worker;

      void queue(std::function<void()>&& work)
      {
        std::lock_guard lock(_mutex);
        if (_quit) return;
        if (!_worker.joinable())
          _worker = std::thread([this] { run(); });
        _work.push_back(std::move(work));
        _wake.notify_one();
      }

      void run()
      {
        std::unique_lock lock(_mutex);
        for (;;)
        {
          _wake.wait(lock, [this] { return _quit || !_work.empty(); });
          if (_quit) return;
          auto work = std::move(_work.front());
          _work.pop_front();
          // Publishers that were stopped go when their tasks have ended.
          std::list<shared_ptr<IRtdPublisher>> ended;
          for (auto i = _ending.begin(); i != _ending.end();)
          {
            const auto next = std::next(i);
            if ((*i)->done()) ended.splice(ended.end(), _ending, i);
            i = next;
          }
          lock.unlock();
          try
          {
            ended.clear();
            work();
            work = nullptr;
          }
          catch (const std::exception& e)
          {
            XLO_ERROR("Rtd server: {0}", e.what());
          }
          lock.lock();
        }
      }

      /// The new value of a topic. An empty one tells its cells to look again.
      void update(const wstring& topic, shared_ptr<const ExcelObj>&& value)
      {
        std::lock_guard lock(_mutex);
        const auto found = _topics.find(topic);
        if (_quit || found == _topics.end()) return;
        found->second.value = std::move(value);
        _ready.insert(found->second.subscribers.begin(), found->second.subscribers.end());
        if (_events && !_ready.empty())
          _events->update_notify(_events->context);
      }

      bool callRtd(const wchar_t* topic) const
      {
        auto [value, status] = tryCallExcel(msxll::xlfRtd, _progId.c_str(), L"", topic);
        return status == 0;
      }

    public:
      explicit LinuxRtdServer(const wstring& progId) : _progId(progId)
      {
        std::lock_guard lock(theServersMutex);
        servers()[_progId] = this;
      }

      ~LinuxRtdServer()
      {
        {
          std::lock_guard lock(theServersMutex);
          servers().erase(_progId);
        }
        clear();
        {
          std::lock_guard lock(_mutex);
          _quit = true;
          _wake.notify_one();
        }
        if (_worker.joinable()) _worker.join();
      }

      // What the host asks.

      void serverStart(const DnaCalcRtdEvents* events)
      {
        std::lock_guard lock(_mutex);
        _events = events;
      }

      void serverTerminate()
      {
        std::lock_guard lock(_mutex);
        _events = nullptr;
        _ready.clear();
      }

      void connect(int32_t id, const wstring& topic)
      {
        shared_ptr<IRtdPublisher> publisher;
        size_t subscribers;
        {
          std::lock_guard lock(_mutex);
          auto& record = _topics[topic];
          _connected[id] = topic;
          record.subscribers.insert(id);
          subscribers = record.subscribers.size();
          publisher = record.publisher;
          // It can have published before its cell was connected.
          if (record.value)
          {
            _ready.insert(id);
            if (_events) _events->update_notify(_events->context);
          }
        }
        if (publisher)
          queue([=] { publisher->connect(subscribers); });
      }

      void disconnect(int32_t id)
      {
        std::unique_lock lock(_mutex);
        const auto connected = _connected.find(id);
        if (connected == _connected.end()) return;
        const auto topic = connected->second;
        _connected.erase(connected);
        _ready.erase(id);
        auto& record = _topics[topic];
        record.subscribers.erase(id);
        const auto publisher = record.publisher;
        if (!publisher)
        {
          if (record.subscribers.empty()) _topics.erase(topic);
          return;
        }
        lock.unlock();
        queue([=, this]
        {
          size_t left = 0;
          {
            // A cell can have connected again by now.
            std::lock_guard lock(_mutex);
            const auto found = _topics.find(topic);
            if (found == _topics.end() || found->second.publisher != publisher) return;
            left = found->second.subscribers.size();
          }
          if (publisher->disconnect(left))
          {
            std::lock_guard lock(_mutex);
            const auto found = _topics.find(topic);
            if (found != _topics.end() && found->second.publisher == publisher && found->second.subscribers.empty())
              _topics.erase(found);
            if (!publisher->done()) _ending.push_back(publisher);
          }
        });
      }

      std::set<int32_t> takeReady()
      {
        std::lock_guard lock(_mutex);
        std::set<int32_t> ready;
        ready.swap(_ready);
        return ready;
      }

      // What xlOil asks.

      void start(const shared_ptr<IRtdPublisher>& topic) override
      {
        auto before = topic;
        {
          std::lock_guard lock(_mutex);
          auto& record = _topics[topic->topic()];
          if (record.publisher == topic) return;
          std::swap(record.publisher, before);
          if (before) _ending.push_back(before);
        }
        if (before) before->stop();
      }

      shared_ptr<const ExcelObj> subscribe(const wchar_t* topic) override
      {
        callRtd(topic);
        return peek(topic);
      }

      void subscribeOnly(const wchar_t* topic) override { callRtd(topic); }

      shared_ptr<const ExcelObj> peek(const wchar_t* topic) override
      {
        std::lock_guard lock(_mutex);
        const auto found = _topics.find(topic);
        if (found == _topics.end()) return nullptr;
        return found->second.value ? found->second.value : std::make_shared<ExcelObj>(CellError::NA);
      }

      bool publish(const wchar_t* topic, ExcelObj&& value = ExcelObj(std::clock())) override
      {
        update(topic, std::make_shared<ExcelObj>(std::move(value)));
        return true;
      }

      bool drop(const wchar_t* topic) override
      {
        shared_ptr<IRtdPublisher> publisher;
        {
          std::lock_guard lock(_mutex);
          const auto found = _topics.find(topic);
          if (found == _topics.end()) return false;
          std::swap(publisher, found->second.publisher);
        }
        if (publisher) publisher->stop();
        publisher.reset();
        update(topic, nullptr);
        return true;
      }

      void clear() override
      {
        std::vector<shared_ptr<IRtdPublisher>> publishers;
        {
          std::lock_guard lock(_mutex);
          for (auto& [name, record] : _topics)
            if (record.publisher) publishers.push_back(std::move(record.publisher));
          for (auto& ending : _ending) publishers.push_back(std::move(ending));
          _topics.clear();
          _ending.clear();
          _ready.clear();
          _work.clear();
        }
        for (auto& publisher : publishers) publisher->stop();
      }

      const wchar_t* progId() const noexcept override { return _progId.c_str(); }
      void testConnect(long id, const std::wstring_view& topic) override { connect((int32_t)id, wstring(topic)); }
      void testDisconnect(long id) override { disconnect((int32_t)id); }
    };

    shared_ptr<IRtdServer> newRtdServer(const wchar_t* progId, const wchar_t*)
    {
      static std::atomic<int> count = 0;
      return std::make_shared<LinuxRtdServer>(progId ? wstring(progId) : L"xlOil.Rtd." + std::to_wstring(++count));
    }
  }
}

using xloil::COM::LinuxRtdServer;
#define RTD_EXPORT extern "C" __attribute__((visibility("default")))
#define SERVER(handle) reinterpret_cast<LinuxRtdServer*>(handle)

namespace
{
  // An exception may not leave through the host's code.
  template <class F> int32_t guarded(F&& work) noexcept
  {
    try { work(); return 0; }
    catch (const std::exception& e) { XLO_ERROR("Rtd server: {0}", e.what()); }
    catch (...) {}
    return (int32_t)0x80004005;
  }

  wstring lower(wstring text)
  {
    for (auto& letter : text)
      if (letter >= L'A' && letter <= L'Z') letter += 32;
    return text;
  }
}

RTD_EXPORT int64_t DnaCalcRtdCreate(const char16_t* progId)
{
  const auto wanted = lower(reinterpret_cast<const wchar_t*>(progId));
  std::lock_guard lock(xloil::COM::theServersMutex);
  for (const auto& [name, server] : xloil::COM::servers())
    if (lower(name) == wanted) return reinterpret_cast<int64_t>(server);
  return 0;
}

RTD_EXPORT int32_t DnaCalcRtdServerStart(int64_t server, const DnaCalcRtdEvents* events, int32_t* started)
{
  *started = 1;
  return guarded([&] { SERVER(server)->serverStart(events); });
}

RTD_EXPORT int32_t DnaCalcRtdConnectData(
  int64_t server, int32_t topic, const char16_t* const* strings, int32_t count, DnaCalcRtdSink sink, void* context)
{
  if (count < 1) return (int32_t)0x80070057;
  const auto status = guarded([&] { SERVER(server)->connect(topic, reinterpret_cast<const wchar_t*>(strings[0])); });
  const DnaCalcRtdValue empty{};
  return status < 0 ? status : sink(context, 0, topic, &empty);
}

RTD_EXPORT int32_t DnaCalcRtdRefreshData(int64_t server, DnaCalcRtdSink sink, void* context, int32_t* count)
{
  const auto ready = SERVER(server)->takeReady();
  *count = (int32_t)ready.size();
  const DnaCalcRtdValue empty{};
  for (const auto topic : ready)
    if (const auto status = sink(context, 0, topic, &empty); status < 0) return status;
  return 0;
}

RTD_EXPORT int32_t DnaCalcRtdDisconnectData(int64_t server, int32_t topic)
{
  return guarded([&] { SERVER(server)->disconnect(topic); });
}

RTD_EXPORT int32_t DnaCalcRtdHeartbeat(int64_t, int32_t* alive)
{
  *alive = 1;
  return 0;
}

RTD_EXPORT int32_t DnaCalcRtdServerTerminate(int64_t server)
{
  return guarded([&] { SERVER(server)->serverTerminate(); });
}
