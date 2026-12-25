// dc-vengg: xlOil's plugin loading and settings-file search on Linux (what PluginLoader.cpp, AddinLoader.cpp's
// createContext and Settings.cpp's findSettingsFile do on Windows).
//
//  * findSettingsFile: "<xll name>.ini" in XLOIL_SETTINGS_DIR if that is set, else in the user's settings directory
//    (%APPDATA%\xlOil on Windows: $APPDATA/xlOil if APPDATA is set, else $XDG_CONFIG_HOME/xlOil, else ~/.config/xlOil),
//    and if it is not there, beside the XLL.
//  * loadPluginForAddin: [Addin] Plugins = ["name", ...] (and PluginSearchPattern, a glob in the XLL's directory)
//    name plugins; each is dlopen'ed (the directory of this library, then the XLL's: "<name>.so", "lib<name>.so",
//    "lib<lowercase name>.so"), its entry point (xloil_init, else "<lowercase name>_init" as xlOil_Python's
//    xloil_python_init) is called with Load once per process and Attach for each add-in.
//  * xloil_linux_open_addin: what an XLL's xlAutoOpen calls: find and parse the settings, set up the log (level, file,
//    rotation), create the AddinContext and load its plugins.
#include <xloil/RtdServer.h>
#include <xloil/Interface.h>
#include <xloil/Log.h>
#include <xloil/State.h>
#include <xloil/StringUtils.h>
#include <xloil/Throw.h>
#include <xloil/Version.h>
#include <xlOil/Loaders/PluginLoader.h>
#include <xlOilHelpers/Settings.h>
#define TOML_ABI_NAMESPACES 0
#include <toml++/toml.h>
#include <dlfcn.h>
#include <fnmatch.h>
#include <algorithm>
#include <cctype>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <map>
#include <memory>
#include <set>
#include <string>
#include <vector>

namespace fs = std::filesystem;

namespace xloil { namespace detail {
  XLOIL_EXPORT bool logConfigure(const char* level, const char* file, size_t maxKb, size_t numFiles);
}}

namespace xloil
{
  void openQueue(const std::string& xllPath);  // linux_thread.cpp
  void closeQueue(const std::string& xllPath);

  namespace
  {
    std::string lower(std::string s)
    {
      std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return (char)std::tolower(c); });
      return s;
    }
    std::string narrow(const std::wstring& w) { return utf16ToUtf8(w); }
    std::string envVar(const char* name)
    {
      const char* v = std::getenv(name);
      return v ? v : "";
    }

    struct LoadedPlugin { void* handle; PluginInitFunc init; };
    std::map<std::string, LoadedPlugin>& loadedPlugins()
    {
      static std::map<std::string, LoadedPlugin> plugins;
      return plugins;
    }
    const toml::table& emptyTable() { static toml::table t; return t; }

    /// This library's directory (where the plugin libraries live beside it).
    fs::path coreDir()
    {
      Dl_info info;
      if (dladdr((void*)&emptyTable, &info) && info.dli_fname)
        return fs::path(info.dli_fname).parent_path();
      return fs::path();
    }
  }

  namespace Settings
  {
    std::vector<std::wstring> plugins(const toml::view_node& root)
    {
      std::vector<std::wstring> result;
      if (auto array = root["Plugins"].as_array())
        for (auto& x : *array)
          result.push_back(utf8ToUtf16(x.value_or("")));
      return result;
    }
    std::wstring pluginSearchPattern(const toml::view_node& root)
    {
      return utf8ToUtf16(root["PluginSearchPattern"].value_or(std::string()));
    }
  }

  /// The settings file for an XLL, or an empty path.
  static fs::path findSettingsPath(const std::string& xllPath)
  {
    const auto name = fs::path(xllPath).stem().string() + ".ini";
    std::error_code ec;
    fs::path candidate;
    if (const auto dir = envVar("XLOIL_SETTINGS_DIR"); !dir.empty())
      candidate = fs::path(dir) / name;
    else if (const auto appdata = envVar("APPDATA"); !appdata.empty())
      candidate = fs::path(appdata) / "xlOil" / name;
    else if (const auto xdg = envVar("XDG_CONFIG_HOME"); !xdg.empty())
      candidate = fs::path(xdg) / "xlOil" / name;
    else if (const auto home = envVar("HOME"); !home.empty())
      candidate = fs::path(home) / ".config" / "xlOil" / name;
    if (!candidate.empty() && fs::exists(candidate, ec))
      return candidate;
    candidate = fs::path(xllPath).parent_path() / name;
    return fs::exists(candidate, ec) ? candidate : fs::path();
  }

  bool loadPluginForAddin(AddinContext& context, const std::wstring& pluginName) noexcept
  {
    const auto name = narrow(pluginName);
    try
    {
      const auto xllDir = fs::path(narrow(context.pathName())).parent_path();
      auto& plugins = loadedPlugins();
      const auto settings = context.settings();
      const toml::table* found_table = nullptr;
      if (settings)
        for (const auto& [key, value] : *settings)
          if (lower(std::string(key.str())) == lower(name) && value.is_table())
            found_table = value.as_table();
      const toml::table& table = found_table ? *found_table : emptyTable();
      auto found = plugins.find(name);
      if (found == plugins.end())
      {
        std::error_code ec;
        std::string chosen;
        for (const auto& dir : { coreDir(), xllDir })
          for (const auto& file : { name + ".so", "lib" + name + ".so", "lib" + lower(name) + ".so" })
            if (chosen.empty() && fs::exists(dir / file, ec))
              chosen = (dir / file).string();
        if (chosen.empty())
          XLO_THROW("Couldn't find the plugin library for '{0}' ({1}.so, lib{1}.so)", name, lower(name));
        XLO_INFO("Loading plugin {0} from {1}", name, chosen);
        // RTLD_GLOBAL: the plugin's own extension modules (numpy) resolve its libraries from the global namespace
        void* lib = dlopen(chosen.c_str(), RTLD_NOW | RTLD_GLOBAL);
        if (!lib)
          XLO_THROW("dlopen failed: {0}", std::string(dlerror()));
        auto init = (PluginInitFunc)dlsym(lib, "xloil_init");
        if (!init)
          init = (PluginInitFunc)dlsym(lib, (lower(name) + "_init").c_str());
        if (!init)
          XLO_THROW("Couldn't find plugin entry point (xloil_init, {0}_init)", lower(name));
        PluginContext load{ PluginContext::Load, pluginName.c_str(), table, XLOIL_MAJOR_VERSION, XLOIL_MINOR_VERSION, XLOIL_PATCH_VERSION };
        // On Windows the plugin loads for xlOil.xll itself, which outlives every add-in. Here a context stands for it.
        static std::map<std::string, std::shared_ptr<AddinContext>> cores;
        auto& core = cores[name];
        core = std::make_shared<AddinContext>(utf8ToUtf16((coreDir() / "xlOil.xll").string()),
          settings ? std::make_shared<toml::table>(*settings) : std::make_shared<toml::table>(), std::wstring_view());
        if (init(core.get(), load) < 0)
          XLO_THROW("Initialisation failed");
        found = plugins.emplace(name, LoadedPlugin{ lib, init }).first;
        XLO_DEBUG("Finished loading plugin {0}", name);
      }
      PluginContext attach{ PluginContext::Attach, pluginName.c_str(), table, XLOIL_MAJOR_VERSION, XLOIL_MINOR_VERSION, XLOIL_PATCH_VERSION };
      if (found->second.init(&context, attach) < 0)
      {
        XLO_ERROR("Failed to attach addin {0} to plugin {1}", narrow(context.pathName()), name);
        return false;
      }
      return true;
    }
    catch (const std::exception& e)
    {
      XLO_ERROR("Plugin load failed for {0}: {1}", name, e.what());
      return false;
    }
  }

  bool detachPluginForAddin(AddinContext& context, const std::wstring& pluginName) noexcept
  {
    const auto it = loadedPlugins().find(narrow(pluginName));
    if (it == loadedPlugins().end()) return false;
    PluginContext detach{ PluginContext::Detach, pluginName.c_str(), emptyTable(), XLOIL_MAJOR_VERSION, XLOIL_MINOR_VERSION, XLOIL_PATCH_VERSION };
    return it->second.init(&context, detach) >= 0;
  }

  void unloadAllPlugins() noexcept {}  // plugins stay mapped for the life of the process (dc-snz.21 owns teardown)

  /// Adds the plugins a PluginSearchPattern glob finds in the XLL's directory.
  static void searchPlugins(AddinContext& context, const toml::view_node& addinSettings)
  {
    const auto pattern = narrow(Settings::pluginSearchPattern(addinSettings));
    if (pattern.empty()) return;
    std::error_code ec;
    std::set<std::wstring> names;
    for (const auto& entry : fs::directory_iterator(fs::path(narrow(context.pathName())).parent_path(), ec))
      if (fnmatch(pattern.c_str(), entry.path().filename().c_str(), 0) == 0)
        names.insert(utf8ToUtf16(entry.path().stem().string()));
    // plugins [Addin] Plugins already names were loaded by AddinContext::loadPlugins
    const auto named = Settings::plugins(addinSettings);
    for (const auto& n : names)
      if (std::find(named.begin(), named.end(), n) == named.end())
        loadPluginForAddin(context, n);
  }
}

static auto& openContexts()
{
  static std::map<std::string, std::shared_ptr<xloil::AddinContext>> contexts;
  return contexts;
}

// What an XLL's xlAutoOpen calls. Returns 1 when the add-in context was created (a settings file is optional) and every
// plugin it names loaded, 0 otherwise. `python`: without a settings file, or one that names no plugin, xlOil_Python loads.
static int openAddin(const char* xllPath, bool python)
{
  using namespace xloil;
  Environment::initAppContext();
  openQueue(xllPath);
  const auto ini = findSettingsPath(xllPath);
  auto settings = std::make_shared<toml::table>();
  if (!ini.empty())
  {
    try { *settings = toml::parse_file(ini.string()); }
    catch (const toml::parse_error& e)
    {
      std::fprintf(stderr, "xlOil: cannot parse %s: %s\n", ini.c_str(), e.what());
    }
  }
  if (python)
  {
    settings->insert("Addin", toml::table{});
    if (auto addin = (*settings)["Addin"].as_table())
      addin->insert("Plugins", toml::array{ "xlOil_Python" });
    settings->insert("xlOil_Python", toml::table{});
    // The functions are registered before xlAutoOpen returns, as the host expects them.
    if (auto own = (*settings)["xlOil_Python"].as_table())
      own->insert("UseLoaderThread", false);
  }
  // [Addin] LogLevel / LogFile / LogMaxSize (KB) / LogNumberOfFiles, as in xlOil's own settings. With a settings file the
  // log file defaults to "<ini name>.log" beside it on Windows; here no LogFile means stderr (dc-g5mi9).
  const auto addin = (*settings)["Addin"];
  const auto level = addin["LogLevel"].value_or(std::string());
  const auto file = addin["LogFile"].value_or(std::string());
  const auto maxKb = (size_t)addin["LogMaxSize"].value_or(1024);
  const auto numFiles = (size_t)addin["LogNumberOfFiles"].value_or(2);
  if (!detail::logConfigure(level.c_str(), file.c_str(), maxKb, numFiles))
    std::fprintf(stderr, "xlOil: cannot open log file %s\n", file.c_str());
  if (ini.empty())
    XLO_DEBUG("No settings file found for '{0}'", std::string(xllPath));
  else
    XLO_INFO("Found settings file '{0}' for '{1}'", ini.string(), std::string(xllPath));
  auto& contexts = openContexts();
  auto context = std::make_shared<AddinContext>(utf8ToUtf16(xllPath), settings, utf8ToUtf16(file));
  contexts[xllPath] = context;
  context->loadPlugins();
  searchPlugins(*context, std::as_const(*settings)["Addin"]);
  return 1;
}

extern "C" __attribute__((visibility("default"))) int xloil_linux_open_addin(const char* xllPath)
{
  return openAddin(xllPath, false);
}

extern "C" __attribute__((visibility("default"))) int xloil_linux_open_python_addin(const char* xllPath)
{
  return openAddin(xllPath, true);
}

/// What the .xll of a Python add-in calls in xlAutoClose. Python stays for the other add-ins and for the next opening.
extern "C" __attribute__((visibility("default"))) int xloil_linux_close_addin(const char* xllPath)
{
  using namespace xloil;
  auto& contexts = openContexts();
  const auto found = contexts.find(xllPath);
  if (found == contexts.end()) return 1;
  // Its files first, while the add-in that they name is there.
  const auto sources = found->second->sources();
  for (const auto& [name, source] : sources) found->second->erase(source);
  found->second->detachPlugins();
  contexts.erase(found);
  closeQueue(xllPath);
  if (contexts.empty()) rtdAsyncServerClear();
  return 1;
}
