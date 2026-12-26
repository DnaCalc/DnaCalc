// dc-g5mi9: the Linux log sink behind xloil/Log.h (built without spdlog): level filter, optional file, UTF-8 lines.
// Lives in libxloil_core so every xlOil library (core, xlOil_Python, add-ins) writes through one sink.
#include <xloil/Log.h>
#include <xloil/StringUtils.h>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <filesystem>
#include <mutex>
#include <string>
#include <sys/file.h>
#include <unistd.h>

namespace xloil { namespace detail {
  XLOIL_EXPORT bool logConfigure(const char* level, const char* file, size_t maxKb, size_t numFiles);
  namespace {
    std::mutex g_mutex;
    FILE* g_file = nullptr;
    // dc-vengg: rotation as spdlog's rotating_file_sink (what xlOil uses on Windows): LogMaxSize is in KB, 0 = never
    // rotate; LogNumberOfFiles rotated files are kept, named "stem.1.ext" (newest) .. "stem.N.ext".
    std::string g_path;
    size_t g_maxBytes = 0, g_numFiles = 0, g_size = 0;
    std::string rotatedName(int index)
    {
      if (index == 0) return g_path;
      std::filesystem::path p(g_path);
      return (p.parent_path() / (p.stem().string() + "." + std::to_string(index) + p.extension().string())).string();
    }
    FILE* openLog(const std::string& path)
    {
      FILE* f = std::fopen(path.c_str(), "a");
      if (f) g_size = (size_t)std::max<long>(0, ftell(f));
      return f;
    }
    void rotate()
    {
      std::fclose(g_file);
      g_file = nullptr;
      std::error_code ec;
      for (int i = (int)g_numFiles; i > 0; --i)
      {
        const auto src = rotatedName(i - 1), dst = rotatedName(i);
        if (!std::filesystem::exists(src, ec)) continue;
        std::filesystem::remove(dst, ec);
        std::filesystem::rename(src, dst, ec);
      }
      if (g_numFiles == 0) std::filesystem::remove(g_path, ec);
      g_file = std::fopen(g_path.c_str(), "w");
      if (g_file) flock(fileno(g_file), LOCK_EX | LOCK_NB);
      g_size = 0;
    }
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
    char head[96];
    const int headLen = std::snprintf(head, sizeof head, "[%s.%03d] [xlOil] [%s] ", stamp, ms, kNames[level < 0 ? 0 : level > 5 ? 5 : level]);
    const size_t lineLen = (size_t)headLen + msg.size() + 1;
    if (g_file && g_maxBytes && g_size > 0 && g_size + lineLen > g_maxBytes) rotate();
    FILE* out = g_file ? g_file : stderr;
    std::fprintf(out, "%s%s\n", head, msg.c_str());
    std::fflush(out);
    if (g_file) g_size += lineLen;
  }
  bool logConfigure(const char* level, const char* file)
  {
    return logConfigure(level, file, 0, 0);
  }
  bool logConfigure(const char* level, const char* file, size_t maxKb, size_t numFiles)
  {
    if (level && *level) g_level.store(parseLevel(level, defaultLevel()));
    else if (g_level.load() < 0) g_level.store(defaultLevel());
    std::lock_guard<std::mutex> lock(g_mutex);
    bool ok = true;
    if (g_file) { std::fclose(g_file); g_file = nullptr; }
    g_path.clear(); g_maxBytes = maxKb * 1024; g_numFiles = numFiles; g_size = 0;
    if (file && *file)
    {
      g_path = file;
      // xlOil on Windows opens the file exclusively and, if another Excel instance holds it, writes to
      // "<stem>.<thread id>.log" instead; here the lock is flock and the suffix is the process id.
      g_file = openLog(g_path);
      if (g_file && flock(fileno(g_file), LOCK_EX | LOCK_NB) != 0)
      {
        std::fclose(g_file);
        std::filesystem::path p(g_path);
        g_path = (p.parent_path() / (p.stem().string() + "." + std::to_string((long)getpid()) + ".log")).string();
        g_file = openLog(g_path);
      }
      ok = g_file != nullptr;
    }
    return ok;
  }
}}

namespace xloil
{
  std::string detail::logFile()
  {
    std::lock_guard<std::mutex> lock(g_mutex);
    return g_file ? g_path : std::string();
  }

  std::wstring loggerAddRotatingFileSink(
    const std::shared_ptr<HostLogger>&, const std::wstring_view& logFilePath, const char* logLevel, size_t maxFileSizeKb, size_t numFiles)
  {
    auto path = utf16ToUtf8(std::wstring(logFilePath));
    std::replace(path.begin(), path.end(), '\\', '/');
    std::error_code ec;
    std::filesystem::create_directories(std::filesystem::path(path).parent_path(), ec);
    detail::logConfigure(logLevel, path.c_str(), maxFileSizeKb, numFiles);
    return utf8ToUtf16(detail::logFile());
  }
}

#include <xloil/LogWindow.h>

namespace xloil
{
  /// There is no window: what went wrong while an add-in was opened goes to the log.
  void loadFailureLogWindow(HINSTANCE, const std::wstring_view& msg, bool)
  {
    detail::logWrite(detail::LogError, utf16ToUtf8(std::wstring(msg)));
  }
}
