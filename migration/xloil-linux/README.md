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
