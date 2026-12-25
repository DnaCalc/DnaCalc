// xlOil's Event::DirectoryChange off Windows, with inotify. With it, a Python file that is saved is loaded again.
#include <xloil/Events.h>
#include <xloil/Log.h>
#include <xloil/StringUtils.h>
#include <sys/inotify.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include <chrono>
#include <cstddef>
#include <map>
#include <mutex>
#include <set>
#include <string>
#include <thread>
#include <tuple>

namespace xloil
{
  namespace Event
  {
    std::wstring to_wstring(const FileAction x)
    {
      return x == FileAction::Add ? L"add" : x == FileAction::Delete ? L"delete" : L"modify";
    }

    namespace
    {
      struct Folder { std::wstring path; std::weak_ptr<DirectoryChangeEvent_t> event; };

      // They live as long as the process, as the thread does.
      auto& theLock = *new std::mutex();
      auto& theFolders = *new std::map<int, Folder>();

      FileAction action(uint32_t mask)
      {
        return mask & (IN_DELETE | IN_MOVED_FROM) ? FileAction::Delete
          : mask & IN_CREATE ? FileAction::Add : FileAction::Modify;
      }

      void read(int files)
      {
        alignas(inotify_event) char buffer[16384];
        for (;;)
        {
          const auto size = ::read(files, buffer, sizeof(buffer));
          if (size <= 0) return;
          // One save can be several changes: an editor empties a file and then fills it.
          std::this_thread::sleep_for(std::chrono::milliseconds(100));
          std::set<std::tuple<int, std::string, FileAction>> changes;
          const auto collect = [&](ssize_t length)
          {
            for (ssize_t at = 0; at < length;)
            {
              const auto* change = reinterpret_cast<const inotify_event*>(buffer + at);
              if (change->len) changes.emplace(change->wd, change->name, action(change->mask));
              at += offsetof(inotify_event, name) + change->len;
            }
          };
          collect(size);
          if (int more = 0; ioctl(files, FIONREAD, &more) == 0 && more > 0)
            collect(::read(files, buffer, sizeof(buffer)));
          for (const auto& [folder, file, what] : changes)
          {
            std::shared_ptr<DirectoryChangeEvent_t> event;
            std::wstring path;
            {
              std::lock_guard lock(theLock);
              const auto found = theFolders.find(folder);
              if (found == theFolders.end()) continue;
              path = found->second.path;
              event = found->second.event.lock();
              if (!event)
              {
                inotify_rm_watch(files, folder);
                theFolders.erase(found);
                continue;
              }
            }
            event->fire(path.c_str(), utf8ToUtf16(file).c_str(), what);
          }
        }
      }
    }

    /// The files of the folder itself. The folders within it are not watched.
    std::shared_ptr<DirectoryChangeEvent_t> DirectoryChange(const std::wstring& path, const bool)
    {
      static const int files = inotify_init1(IN_CLOEXEC);
      static const bool reading = files >= 0 && (std::thread(read, files).detach(), true);
      std::lock_guard lock(theLock);
      const int folder = reading ? inotify_add_watch(files, utf16ToUtf8(path).c_str(),
        IN_CREATE | IN_CLOSE_WRITE | IN_MOVED_TO | IN_MOVED_FROM | IN_DELETE | IN_ONLYDIR) : -1;
      // The kernel gives one number for one folder, however often it is asked.
      const auto found = theFolders.find(folder);
      if (auto event = found != theFolders.end() ? found->second.event.lock() : nullptr) return event;
      auto event = std::make_shared<DirectoryChangeEvent_t>(L"DirectoryChange");
      if (folder < 0) XLO_WARN(L"Changes to files in {} are not seen", path);
      else theFolders[folder] = { path, event };
      return event;
    }
  }
}
