// dc-vengg: an XLL whose xlAutoOpen starts xlOil_Python (xloil_python_init Load, then Attach for this XLL),
// which imports xloil_py_test.py beside it; the @xlo.func functions it defines register through the
// dynamic registration pool and are called from formulas by the Linux dispatcher.
#include <xloil/Interface.h>
#include <xloil/ExcelObj.h>
#include <xloil/Log.h>
#include <xloil/State.h>
#include <xloil/Version.h>
#define TOML_ABI_NAMESPACES 0
#include <toml++/toml.h>
#include <dlfcn.h>
#include <string>
#include <cstdio>

using namespace xloil;
extern "C" int xloil_python_init(AddinContext*, const PluginContext&);

extern "C" int xlAutoOpen()
{
  // Extension modules (numpy) resolve the Python C API from the global namespace.
  dlopen("libpython3.14.so.1.0", RTLD_NOW | RTLD_GLOBAL);
  Dl_info info;
  if (!dladdr((void*)&xlAutoOpen, &info)) return 0;
  std::string path = info.dli_fname;
  std::wstring wpath(path.begin(), path.end());
  xloil::Environment::initAppContext();
  // The settings file is named like the XLL, beside it (xlOil's rule): foo.xll reads foo.ini. A missing file is an
  // empty table; one that does not parse is reported and treated the same way.
  static auto settings = std::make_shared<toml::table>();
  const std::string iniPath = path.substr(0, path.rfind('.')) + ".ini";
  if (FILE* f = fopen(iniPath.c_str(), "r"))
  {
    fclose(f);
    try { *settings = toml::parse_file(iniPath); }
    catch (const toml::parse_error& e) { fprintf(stderr, "xlOil: cannot parse %s: %s\n", iniPath.c_str(), e.what()); }
  }
  // [Addin] LogLevel / LogFile, as in xlOil's own settings
  {
    const auto level = (*settings)["Addin"]["LogLevel"].value_or(std::string());
    const auto file = (*settings)["Addin"]["LogFile"].value_or(std::string());
    if (!xloil::detail::logConfigure(level.c_str(), file.c_str()))
      fprintf(stderr, "xlOil: cannot open log file %s\n", file.c_str());
  }
  static AddinContext ctx(wpath, settings, L"");
  // [xlOil_Python] is the plugin's own table
  static toml::table pySettings;
  if (auto t = (*settings)["xlOil_Python"].as_table()) pySettings = *t;
  // import on the calling thread: registration then happens before xlAutoOpen returns
  pySettings.insert_or_assign("UseLoaderThread", false);
  PluginContext load{ PluginContext::Load, L"xlOil_Python", pySettings,
    XLOIL_MAJOR_VERSION, XLOIL_MINOR_VERSION, XLOIL_PATCH_VERSION };
  int rc = xloil_python_init(&ctx, load);
  fprintf(stderr, "xloil_python_init(Load) = %d\n", rc);
  if (rc != 0) return 0;
  PluginContext attach{ PluginContext::Attach, L"xlOil_Python", pySettings,
    XLOIL_MAJOR_VERSION, XLOIL_MINOR_VERSION, XLOIL_PATCH_VERSION };
  rc = xloil_python_init(&ctx, attach);
  fprintf(stderr, "xloil_python_init(Attach) = %d\n", rc);
  return rc == 0 ? 1 : 0;
}

extern "C" void xlAutoFree12(msxll::XLOPER12* p)
{
  if (!p) return;
  delete static_cast<ExcelObj*>(p);
}
