# xlOil on Linux (dc-vengg)

xlOil (Apache-2.0, Copyright 2020 Steven Cunnane, github.com/cunnane/xlOil) with its Python plugin, built from source for
Linux against calc-xll-abi's `xlcall.h` and loaded by `calc-xll-host`. For who writes an add-in:
[LINUX_ADDINS.md](../../docs/architecture/LINUX_ADDINS.md). This page is for who changes the port. Nothing here is pushed upstream.

`migration/linux-addins.sh build xloil` and `... test xloil` do everything from nothing: fetch, patch, build, pack, test.

## What is here

| | |
|---|---|
| `xlOil-0.22.1-linux-shim.patch` | our edits to xlOil at commit `920c71f5e33e8b8ab715dc1d72d1216b16e6eacc` (Version.txt 0.22.1) |
| `python/xlOil_Python-linux.patch` | our edits to the plugin's sources, after `python/prepare-python-sources.sh` made them UTF-8 with LF |
| `python/pybind11-xloil-linux.patch` | our edits to xlOil's fork of pybind11 (`1f857db1`) |
| `shim/` | the part of Win32 and of the C library's wide functions that xlOil uses |
| `python/host/` | what stands in for xlOil-COM and xlOil-Dynamic, see below |
| `python/driver/` | the .xll that authors copy (`xloil_addin.cpp`), its two example files, and test add-ins |
| `env.sh`, `build-core.sh`, `python/build-python.sh` | the build. `XLOIL_WORK` holds the sources, `XLOIL_OUT` the result, `OPT` is `-O1` |

The other sources are at xlOil's own submodule commits: spdlog `100f3004`, tomlplusplus `30172438`, CTPL `437e135d`. The
result has `libxloil_core.so`, `libxloil_host.so` (the plugin and the host layer in one; `libxloil_python.so` is a link to it), test add-ins,
and `kit/`, the folder for authors. Python is whatever `python3-config` belongs to; a kit works with that version only.

## 16-bit characters

`-fshort-wchar` keeps `wchar_t` at 16 bits like `XCHAR`, so xlOil's wide strings need no port. glibc, libstdc++ and
libpython expect 32 bits, and every place where the two meet is a trap:

- `shim/wlibc16.cpp` defines `wcslen`, `wmemcpy`, `vswprintf` and the like for 16 bits, hidden inside each library, so
  that none binds to glibc's. A test reads the libraries' symbols and fails when one does.
- `shim/wstring_inst.cpp` instantiates `std::wstring` for each library; `shim/wstring-local.map` keeps it private.
  libstdc++ had bound its own calls to ours.
- `_FORTIFY_SOURCE` must be off: it turns `wmemcpy` into a glibc function that copies 4 bytes an element.
- `std::to_wstring` calls `vswprintf`, so an object that uses it needs `wlibc16.h` before the standard headers.
- libpython's `wchar_t` functions are replaced by UTF-16 codecs (`PyWide.h`), and paths go through `fsPath` and `fsWide`.
- xlOil's wide streams and spdlog's wide formatting are replaced by narrow ones.

An .xll must not end in `.so`, or Python takes it for one of its modules. libpython is opened with `RTLD_GLOBAL`, or numpy
doesn't find its symbols.

## What stands in for Windows

| xlOil | On Linux |
|---|---|
| xlOil-Dynamic: machine code for each registered function | `linux_dynamic.cpp`, `gen_stubs.py`: exported functions made beforehand, 256 for each number of arguments up to 8, 32 for each up to 32 |
| RTD server over COM | `linux_rtd.cpp`: the `DnaCalcRtd*` exports that `calc-xll-host` asks (`src/rtd.rs`). Async and streaming functions and `RtdServer` go through it |
| Application, Workbook, Worksheet, Range over COM | `linux_app.cpp`: the C API function `xlDnaObject`, in commands and events only |
| Events over COM | `linux_app.cpp`, from `xlDnaObject`; `AfterCalculate` from the C API. `SheetBeforeRightClick`, `WorkbookAfterClose`, `WorkbookRename`, `WorkbookActivate`, `WorkbookDeactivate` and those of add-ins being installed never fire |
| Excel's main thread through a hidden window | `linux_thread.cpp`: a queue, and the host's doorbell `DnaCalcPostMacro`. Each add-in has its own hidden commands, so that the host knows who works |
| Directory watching | `linux_files.cpp`: inotify. It loads a saved Python file again |
| Plugins and settings files | `linux_plugins.cpp`: `<add-in>.ini` from `XLOIL_SETTINGS_DIR`, `$XDG_CONFIG_HOME/xlOil` (or `~/.config/xlOil`), or beside the .xll. `Plugins`, `LogLevel`, `LogFile`, `LogMaxSize` and `LogNumberOfFiles` hold |
| Log window and debugger output | `shim/linux_log.cpp`: standard error, or the log file. `XLOIL_LOG=1` shows information and debugging lines too |

Python starts once in a process and is never ended, because numpy can't start twice. An add-in that is closed gives back its functions,
events and live data; the last one leaves Python waiting.

`ExcelGUI` is a Python class here (`python/host/_host_ribbon.py`): it calls the functions that the ribbon's XML names and gives the host the
finished XML through `xlDnaRibbon`, in a macro of the XLL that the ribbon belongs to (`linux_ribbon.cpp`).

Not built: PyCOM, PyRibbon, PyImage and PySource (functions kept with a workbook). The status bar and `Application.Run` have
nothing behind them. A call to one of these throws "not available on Linux" (`python/host/gen_unavailable.py` writes those functions from the missing symbols).

## Changes that would help xlOil itself

They are in the patches and have nothing to do with Linux:
- `rtd.subscribe` started a topic's task again for each cell that asked for it.
- A Python module of a second add-in was counted as the core's, so closing that add-in didn't end it.
- `RtdAsyncManager` held its lock while it called the server.
