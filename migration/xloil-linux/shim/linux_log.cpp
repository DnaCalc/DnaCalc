// dc-g5mi9: the Linux log sink behind xloil/Log.h (built without spdlog): level filter, optional file, UTF-8 lines.
// Lives in libxloil_core so every xlOil library (core, xlOil_Python, add-ins) writes through one sink.
#include <xloil/Log.h>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <mutex>
#include <string>

namespace xloil { namespace detail {
  namespace {
    std::mutex g_mutex;
    FILE* g_file = nullptr;
    std::atomic<int> g_level{ -1 };  // -1: not yet chosen
    const char* const kNames[] = { "trace", "debug", "info", "warn", "error", "off" };
    int defaultLevel() { return std::getenv("XLOIL_LOG") ? LogDebug : LogWarn; }
    int parseLevel(const char* s, int fallback)
    {
      for (int i = 0; i < 6; ++i) if (std::strcmp(s, kNames[i]) == 0) return i;
      if (std::strcmp(s, "warning") == 0) return LogWarn;
      if (std::strcmp(s, "critical") == 0) return LogError;
      return fallback;
    }
  }
  bool logEnabled(int level)
  {
    int cur = g_level.load();
    if (cur < 0) { int expected = -1; g_level.compare_exchange_strong(expected, defaultLevel()); cur = g_level.load(); }
    return level >= cur;
  }
  void logWrite(int level, const std::string& msg)
  {
    using namespace std::chrono;
    const auto now = system_clock::now();
    const std::time_t t = system_clock::to_time_t(now);
    std::tm tm{}; localtime_r(&t, &tm);
    char stamp[40];
    std::strftime(stamp, sizeof stamp, "%Y-%m-%d %H:%M:%S", &tm);
    const int ms = (int)(duration_cast<milliseconds>(now.time_since_epoch()).count() % 1000);
    std::lock_guard<std::mutex> lock(g_mutex);
    FILE* out = g_file ? g_file : stderr;
    std::fprintf(out, "[%s.%03d] [xlOil] [%s] %s\n", stamp, ms, kNames[level < 0 ? 0 : level > 5 ? 5 : level], msg.c_str());
    std::fflush(out);
  }
  bool logConfigure(const char* level, const char* file)
  {
    if (level && *level) g_level.store(parseLevel(level, defaultLevel()));
    else if (g_level.load() < 0) g_level.store(defaultLevel());
    std::lock_guard<std::mutex> lock(g_mutex);
    bool ok = true;
    if (g_file) { std::fclose(g_file); g_file = nullptr; }
    if (file && *file) { g_file = std::fopen(file, "a"); ok = g_file != nullptr; }
    return ok;
  }
}}
