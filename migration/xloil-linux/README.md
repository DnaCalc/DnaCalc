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
- `env.sh`: paths and flags every script uses. `XLOIL_WORK` (default `~/work`) holds the patched upstream clone `xlOil/` and
  the dependency clones `xlOil-deps/`; `XLOIL_OUT` (default `$XLOIL_WORK/xloil-linux-build`) receives the build; `OPT` defaults to `-O1`.
- Build: `build-core.sh`, then `python/build-python.sh` (run with bash, not sourced). One output directory holds
  `libxloil_core.so`, `libxloil_host.so`, `xloil_udf_test.so`, `xloil_py_test.xll`.
- Test: `XLOIL_LINUX_BUILD=$XLOIL_OUT XLOIL_PYTHON_PACKAGE=<xlOil>/libs/xlOil_Python/Package cargo test -p calc-xll-host --test xloil_linux -- --ignored`.

## How the build works

`-fshort-wchar` keeps `wchar_t` at 16 bits like `XCHAR`, so xlOil's wide strings need no port. The cost:
glibc's `w*` functions and libstdc++'s wide streams / `codecvt<wchar_t>` assume 32 bits. The patch
therefore replaces every use of them in the core: `utf16ToUtf8`/`utf8ToUtf16` (own code), date parsing
(narrow streams), `swprintf_s`-family (own formatter), `std::wstring` (instantiated locally with
`-D_GLIBCXX_EXTERN_TEMPLATE=0` plus `wstring_inst.cpp`).

## Not in this build (each is refused or absent, not faked)

- Logging (dc-g5mi9): spdlog stays out (`XLOIL_NO_SPDLOG`: its wide formatting assumes a 32-bit `wchar_t`). `XLO_*` format with fmt
  (narrow or wide), convert wide text to UTF-8 and write through one sink in `libxloil_core` (`shim/linux_log.cpp`): timestamped
  `[time] [xlOil] [level] text` lines, level `trace|debug|info|warn|error|off` (default warn; `XLOIL_LOG=1` makes it debug),
  to stderr or, when set, a file. No rotation, no popup window, no OutputDebugString sink.
- Settings (dc-g5mi9, dc-vengg): `xloil_linux_open_addin(xllPath)` (`python/host/linux_plugins.cpp`, in `libxloil_host.so`; an
  XLL's `xlAutoOpen` calls it) finds `<xll name>.ini` the way xlOil does: `XLOIL_SETTINGS_DIR` if set, else the user's settings
  directory (`%APPDATA%\xlOil` on Windows; here `$APPDATA/xlOil` if APPDATA is set, else `$XDG_CONFIG_HOME/xlOil`, else
  `~/.config/xlOil`), else beside the XLL. TOML, as xlOil reads it. `[Addin] LogLevel`/`LogFile` go to the sink;
  `[xlOil_Python]` is the plugin's settings table (other keys reach xlOil_Python unchanged).
- Log rotation (dc-vengg): `[Addin] LogMaxSize` (KB, default 1024) and `LogNumberOfFiles` (default 2) rotate the log file as
  spdlog's rotating sink does (`x.log`, `x.1.log` newest .. `x.N.log`). A log file another process holds (`flock`) is replaced
  by `<stem>.<pid>.log` (Windows: `<stem>.<thread id>.log`; tested). No `LogFile` still means stderr (Windows writes `<ini name>.log`).
- Plugins (dc-vengg): `[Addin] Plugins = ["xlOil_Python"]` and `PluginSearchPattern` (a glob in the XLL's directory) name
  plugins; `AddinContext::loadPlugins` (upstream code) calls our `loadPluginForAddin`, which dlopens `<name>.so`, `lib<name>.so`
  or `lib<lowercase name>.so` from this library's directory, then the XLL's, calls its entry point (`xloil_init`, else
  `<lowercase name>_init`, i.e. xlOil_Python's `xloil_python_init`) with Load once and Attach per add-in. `libxloil_python.so`
  is a symlink to `libxloil_host.so` (xlOil_Python and the host layer are one library). Detach on close and unload are not done
  (dc-snz.21).
- `xlOil-COM`, `xlOil-Dynamic`, `LogWindow*`: not built (the log window has no Linux form).
- The registry (`RegGetValue`) reports "not found"; no windows are enumerated.

## Evidence and open items (2026-12-01)

- `XLOIL_LINUX_BUILD=<dir> cargo test -p calc-xll-host --test xloil_linux -- --ignored`: a UDF written with
  `XLO_FUNC_START` registers through the real `xlfRegister` path, `=XlOilAdd(A1,3)` gives 5, `=XlOilGreet("DNA")`
  gives "Hello, DNA", and changing A1 recalculates.
- Optimised build (pxl6): the -O1 crash was `_FORTIFY_SOURCE` (Ubuntu turns it on from -O1). It rewrites `wmemcpy` to
  glibc's `__wmemcpy_chk`, which copies 4 bytes per element, so every 16-bit wide-string copy overran its buffer. The
  builds now pass `-U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0`. Two related hazards are closed: every library carries its own
  `wlibc16.o` (`wcschr`, `wcsrchr`, `wmem*` ... as hidden 16-bit definitions) so none binds to glibc's, and
  `shim/wstring-local.map` keeps each library's 16-bit `std::wstring` members private (libstdc++ had been binding its
  internal wide-string calls to ours). Test `the_xloil_libraries_import_no_32_bit_wide_string_routine` reads the
  dynamic symbols of the built libraries and fails on either.
- Fixes the port needed beyond the Win32 shim: `Event::AfterCalculate` is defined nowhere off Windows;
  x86 `_Name@N` export decoration is applied unless `_WIN64`; MSVC `fpclassify` numbering made every
  `ExcelObj(double)` an error; `GetModuleHandle` has to match by file name; calc-xll-host now resolves a bare
  module name among loaded modules (`sys/unix.rs`, like Windows).

## xlOil_Python (dc-vengg, pxl5, 2026-12-01)

- `python/prepare-python-sources.sh <xlOil>/libs/xlOil_Python <out>`: xlOil_Python's sources are UTF-16/CRLF; this makes
  UTF-8/LF copies and applies `python/xlOil_Python-linux.patch` (pybind11 pinned to xlOil's fork `cunnane/pybind11`
  commit `1f857db1ce7d2af8d8fce410db1d007b00b72cc0`, cloned beside the other dependencies).
- `python/build-python.sh`: compiles the subset below at `$OPT` (default -O1; 24 of 33 sources: all of TypeConversion, PyCore, PyHelpers, PyFunctionRegister,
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

### A Python UDF runs on Linux (pxl5, 2026-12-01)

`@xlo.func` functions in a Python module load through the real xlOil_Python (embedded CPython 3.14, pybind11, the `xloil`
Python package), register through `xlfRegister` and calculate from worksheet formulas on Linux.

- Test: `XLOIL_LINUX_BUILD=<dir> XLOIL_PYTHON_PACKAGE=<xlOil>/libs/xlOil_Python/Package
  cargo test -p calc-xll-host --test xloil_linux -- --ignored` (both tests): `=PyAdd(A1,3)` = 5, `=PyGreet("DNA")` =
  "Hello from Python, DNA", A1 -> 10 recalculates to 13. Default run: 2 ignored (they need this build).
- Build order: `python/prepare-python-sources.sh` (patch the UTF-16 sources), `build-core.sh`, `python/build-python.sh` (objects),
  `python/build-host.sh` (Interface.cpp, trampolines, stubs), `python/link-host.sh` (`libxloil_host.so`), `python/build-driver.sh`
  (`xloil_py_test.xll` from `python/driver/`). The scripts take their paths from `env.sh`.
- `python/driver/xloil_py_test.xll` is the XLL: `xlAutoOpen` calls `initAppContext`, then `xloil_python_init` Load and Attach (with
  `UseLoaderThread=false` so registration finishes before `xlAutoOpen` returns), importing `xloil_py_test.py` beside it. The XLL
  must not end in `.so` (Python would import it as an extension module).
- The wide-character clash and its fixes: the core is built `-fshort-wchar` (16-bit `wchar_t`) but libpython, glibc and libstdc++'s
  filesystem and wide-string code assume 32 bits. `PyWide.h` (CPython wide APIs through UTF-16 codecs), `xloil::fsPath`/`fsWide`
  (`std::filesystem::path` from and to wide strings), `wlibc16.cpp` linked into the host library too (its hidden `wmemchr` etc. must
  bind inside each library), pybind11's `py::wstr` patched (`python/pybind11-xloil-linux.patch`).
- Also needed: libpython `dlopen`ed `RTLD_GLOBAL` before numpy's extension modules; `xloil/_paths.py` patched (no `ctypes.windll`);
  `PyLogWriter_linux.cpp` (stderr) for the `_LogWriter` class; `Environment::initAppContext` on Linux (patch of `State.cpp`);
  `XLO_WARN`/`XLO_ERROR` print to stderr in the no-spdlog build (`XLOIL_LOG=1` adds info and debug).
- The COM-backed Excel object model (`Application`, `Workbook`, `Worksheet`, `ExcelRange` ... ~76 symbols) is stubbed by
  `python/host/gen_unavailable.py`: each undefined symbol becomes a function that throws "not available on Linux (<symbol>)".
  Not built: PyCOM, PyRibbon, PyImage, PySource (workbook-linked modules, OneDrive), Python RTD async functions run through
  `rtdAsync` (throws), workbook-local functions, the file watcher (never fires).
- Open: no async/RTD, ribbon or COM; the `Detach`/`Unload` path (`unloadModule`) is a stub; DNA Calc
  desktop/runner and the hosting API do not load the Python add-in yet (bead dc-vengg).
