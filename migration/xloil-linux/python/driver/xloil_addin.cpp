// The add-in file of a Python add-in: a copy of it named MyFunctions.xll loads MyFunctions.py beside it, whose @xlo.func
// functions it registers. xlOil and its Python package are in the folder lib beside it. MyFunctions.ini is optional.
// Python is PYTHONEXECUTABLE, else the python3 of the PATH, so a virtual environment that is active is used.
#include <xloil/ExcelObj.h>
#include <dlfcn.h>
#include <unistd.h>
#include <cstdlib>
#include <sstream>
#include <string>

extern "C" int xloil_linux_open_python_addin(const char* xllPath);
extern "C" int xloil_linux_close_addin(const char* xllPath);

static void findPython()
{
  if (getenv("PYTHONEXECUTABLE")) return;
  std::stringstream folders(getenv("PATH") ? getenv("PATH") : "/usr/bin");
  for (std::string folder; std::getline(folders, folder, ':');)
  {
    const auto python = folder + "/python3";
    if (access(python.c_str(), X_OK) == 0)
    {
      setenv("PYTHONEXECUTABLE", python.c_str(), 1);
      return;
    }
  }
}

extern "C" int xlAutoOpen()
{
  Dl_info info;
  if (!dladdr((void*)&xlAutoOpen, &info)) return 0;
  const std::string path = info.dli_fname;
  const auto package = path.substr(0, path.rfind('/') + 1) + "lib/python";
  const std::string before = getenv("PYTHONPATH") ? getenv("PYTHONPATH") : "";
  if ((":" + before + ":").find(":" + package + ":") == std::string::npos)
    setenv("PYTHONPATH", before.empty() ? package.c_str() : (package + ":" + before).c_str(), 1);
  findPython();
  return xloil_linux_open_python_addin(path.c_str());
}

extern "C" int xlAutoClose()
{
  Dl_info info;
  return dladdr((void*)&xlAutoOpen, &info) ? xloil_linux_close_addin(info.dli_fname) : 0;
}

extern "C" void xlAutoFree12(msxll::XLOPER12* p)
{
  if (!p) return;
  delete static_cast<xloil::ExcelObj*>(p);
}
