// dc-vengg: an XLL that knows nothing of Python. xlAutoOpen hands its own path to xlOil, which finds the settings file
// (XLOIL_SETTINGS_DIR, the user's config directory, beside the XLL), sets up the log and loads the plugins that file names
// ([Addin] Plugins = ["xlOil_Python"]); xlOil_Python then imports the module named like this XLL beside it.
#include <xloil/ExcelObj.h>
#include <dlfcn.h>
#include <string>

extern "C" int xloil_linux_open_addin(const char* xllPath);

extern "C" int xlAutoOpen()
{
  Dl_info info;
  if (!dladdr((void*)&xlAutoOpen, &info)) return 0;
  return xloil_linux_open_addin(info.dli_fname);
}

extern "C" void xlAutoFree12(msxll::XLOPER12* p)
{
  if (!p) return;
  delete static_cast<xloil::ExcelObj*>(p);
}
