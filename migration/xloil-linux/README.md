# xlOil on Linux (dc-vengg)

xlOil (Apache-2.0, Copyright 2020 Steven Cunnane, github.com/cunnane/xlOil) rebuilt from source as an
ELF shared object against calc-xll-abi's portable `xlcall.h` and loaded by the Linux dispatcher
(`calc-xll-host`). Nothing here is pushed upstream.

- Upstream pin: commit `920c71f5e33e8b8ab715dc1d72d1216b16e6eacc` (Version.txt 0.22.1).
- Dependency pins (xlOil's own submodule commits): spdlog `100f30043f33277122e0991c83845a2617172ffd`
  (bundled fmt 7), tomlplusplus `30172438cee64926dc41fdd9c11fb3ba5b2ba9de`, CTPL `437e135dbd94eb65b45533d9ce8ee28b5bd37b6d`.
- `xlOil-0.22.1-linux-shim.patch`: our edits to the upstream tree (`git apply` in a clone at the pin).
- `shim/`: force-included `compat.h` and `win32_linux.h` (the Win32/CRT subset the core uses),
  `wstring_inst.cpp` (the 16-bit `std::wstring` instantiation), `linux_events.cpp`
  (`Event::AfterCalculate`), `xloil_udf_test.cpp` (the UDF fixture).
- `build-core.sh`: builds `libxloil_core.so` and `xloil_udf_test.so`.
- Test: `XLOIL_LINUX_BUILD=<build dir> cargo test -p calc-xll-host --test xloil_linux`.

## How the build works

`-fshort-wchar` keeps `wchar_t` at 16 bits like `XCHAR`, so xlOil's wide strings need no port. The cost:
glibc's `w*` functions and libstdc++'s wide streams / `codecvt<wchar_t>` assume 32 bits. The patch
therefore replaces every use of them in the core: `utf16ToUtf8`/`utf8ToUtf16` (own code), date parsing
(narrow streams), `swprintf_s`-family (own formatter), `std::wstring` (instantiated locally with
`-D_GLIBCXX_EXTERN_TEMPLATE=0` plus `wstring_inst.cpp`).

## Not in this build (each is refused or absent, not faked)

- Logging: `XLOIL_NO_SPDLOG` makes `XLO_*` log macros no-ops (needs a wide-to-UTF-8 sink for spdlog).
- `xlOil-COM`, `xlOil-Dynamic`, `LogWindow*`, `src/xlOil` (plugin loader, Interface.cpp, Settings.cpp),
  xlOil_Python: not built yet.
- The registry (`RegGetValue`) reports "not found"; no windows are enumerated.

## Evidence and open items (2026-12-01)

- `XLOIL_LINUX_BUILD=<dir> cargo test -p calc-xll-host --test xloil_linux -- --ignored`: a UDF written with
  `XLO_FUNC_START` registers through the real `xlfRegister` path, `=XlOilAdd(A1,3)` gives 5, `=XlOilGreet("DNA")`
  gives "Hello, DNA", and changing A1 recalculates.
- Build paths in `build-core.sh` are this machine's (`~/work/xlOil`, `~/work/xlOil-deps`, `~/work/xlOil-shim`).
- Built at `-O0` only. At `-O1` the core crashes in registration (a `std::wstring` copy reads a corrupt pointer;
  ASan and UBSan at `-O0`/`-O1`+UBSan run clean, so it is optimiser-sensitive undefined behaviour not yet found).
- Fixes the port needed beyond the Win32 shim: `Event::AfterCalculate` is defined nowhere off Windows;
  x86 `_Name@N` export decoration is applied unless `_WIN64`; MSVC `fpclassify` numbering made every
  `ExcelObj(double)` an error; `GetModuleHandle` has to match by file name; calc-xll-host now resolves a bare
  module name among loaded modules (`sys/unix.rs`, like Windows).

## xlOil_Python (dc-vengg, pxl5, 2026-12-01)

- `python/prepare-python-sources.sh <xlOil>/libs/xlOil_Python <out>`: xlOil_Python's sources are UTF-16/CRLF; this makes
  UTF-8/LF copies and applies `python/xlOil_Python-linux.patch` (pybind11 pinned to xlOil's fork `cunnane/pybind11`
  commit `1f857db1ce7d2af8d8fce410db1d007b00b72cc0`, cloned beside the other dependencies).
- `python/build-python.sh`: compiles the subset below at `-O0` (24 of 33 sources: all of TypeConversion, PyCore, PyHelpers, PyFunctionRegister,
  PyAddin, PyCache, PyEvents, PyAddress, PyRunLater, PyObjectGC, EventLoop, AsyncFunctions, Main).
- The wide-character clash: the core is built `-fshort-wchar` (16-bit `wchar_t`, like `XCHAR`) but libpython's `wchar_t`
  APIs are 32-bit. `PyWide.h` replaces every use (`PyUnicode_FromWideChar`, `AsWideChar`, `AsWideCharString`, `PyConfig_SetString`)
  with UTF-16 codecs / `PyConfig_SetBytesString`.
- Other fixes: MSVC-only constructs (`default` as an identifier, in-class explicit specialisation, `std::future::_Is_ready`,
  unqualified lookup into dependent bases, `std::exception(const char*)`, unordered_map bucket internals in `ObjectCache.h`).
- Not built: PyCOM, PyRibbon, PyAppObjects, PyRtd, PyStatusBar, PyAppCallRun, PyLogWriter, PyImage, PySource (COM, OLE, registry, spdlog sink).
- State: all 24 objects compile; linking `libxloil_python.so` is not done: the undefined symbols are in
  `src/xlOil` (Interface, plugin loader), `xlOil-Dynamic` (asmjit thunks, `DynamicSpec`), `xlOil-COM` (Event definitions, `ExcelThread`, RTD).

### libxloil_host.so (pxl5): linking xlOil_Python (2026-12-01)

- `python/host/gen_stubs.py` + `linux_dynamic.cpp`: replaces xlOil-Dynamic's PE thunks. 960 exported C functions
  `xloil_stub_<arity>_<slot>` (arities 0..32, 64 slots up to 8 args, 16 above) with the Excel C API signature; a slot holds a
  callback and context, and registration is the ordinary `xlfRegister` naming `libxloil_host.so`.
- `python/host/linux_host_stubs.cpp`: the xlOil-COM events (defined, never fired), `InXllContext`, `runExcelThreadImpl` (runs inline),
  and refusals for `thisApp`, COM objects, `ExcelRange`, RTD async, workbook-local functions, `Settings::plugins`, plugin loading.
- `python/build-host.sh`: compiles `src/xlOil/Interface.cpp` (patched: no `FindFirstFile` plugin search off Windows) and the two files above.
- State: `build-py/*.o` + host objects link into one `libxloil_host.so` (`-lxloil_core -lpython3.14`, `--no-undefined` clean) exporting
  `xloil_python_init`. Not yet run: nothing has called `xloil_python_init` or imported `xloil_core`.

### Embedded CPython boots (pxl5, 2026-12-01)

- `python/driver/xloil_py_test.{cpp,py}`: an XLL whose `xlAutoOpen` calls `xloil_python_init` (Load, then Attach) and a Python
  module beside it with two `@xlo.func` functions. Test: `XLOIL_LINUX_BUILD=<dir> XLOIL_PYTHON_PACKAGE=<xlOil>/libs/xlOil_Python/Package
  cargo test -p calc-xll-host --test xloil_linux -- --ignored an_xloil_python` (written, not passing yet).
- Reached so far: the interpreter starts, `xloil_core` (pybind11 module) and numpy import, `xloil_core` exposes `_LogWriter`
  (`PyLogWriter_linux.cpp`, stderr, replaces the spdlog one), `import xloil` begins. It stops at `xloil.Range`, which
  `PyAppObjects.cpp` defines together with the COM-backed Application/Workbook/Worksheet classes (not built).
- Needs: libpython loaded `RTLD_GLOBAL` before numpy's C extension modules (the driver `dlopen`s it); `std::filesystem::path` from
  wide strings goes through `xloil::fsPath`/`fsWide` (shim `win32_linux.h`) because libstdc++ assumes 32-bit `wchar_t`;
  `xloil/_paths.py` patched (no `ctypes.windll`); pybind11's `py::wstr` patched to UTF-16 codecs (`python/pybind11-xloil-linux.patch`).
- Logging: `XLO_WARN`/`XLO_ERROR` print to stderr in the no-spdlog build; `XLOIL_LOG=1` adds info and debug.
