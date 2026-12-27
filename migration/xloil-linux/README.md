# xlOil on Linux (dc-vengg)

xlOil (Apache-2.0, Copyright 2020 Steven Cunnane, github.com/cunnane/xlOil), its C++ library, its plugins for SQL, tools and Python,
and its test add-in, built from source for Linux against calc-xll-abi's `xlcall.h` and loaded by `calc-xll-host`. For who writes an add-in:
[LINUX_ADDINS.md](../../docs/architecture/LINUX_ADDINS.md). This page is for who changes the port. Nothing here is pushed upstream.

`migration/linux-addins.sh build xloil` and `... test xloil` do everything from nothing: fetch, patch, build, pack, test.

## What is here

| | |
|---|---|
| `xlOil-0.22.1-linux-shim.patch` | our edits to xlOil at commit `920c71f5e33e8b8ab715dc1d72d1216b16e6eacc` (Version.txt 0.22.1) |
| `python/xlOil_Python-linux.patch` | our edits to the plugin's sources, after `python/prepare-python-sources.sh` made them UTF-8 with LF |
| `python/pybind11-xloil-linux.patch` | our edits to xlOil's fork of pybind11 (`1f857db1`) |
| `shim/` | the part of Win32 and of the C library's wide functions that xlOil uses |
| `host/` | what stands in for xlOil-COM and xlOil-Dynamic, see below. Three of their sources are compiled as they are. Nothing in it needs Python |
| `python/host/` | the same for the Python plugin alone: `to_com()` and `ExcelGUI` |
| `cpp/` | for authors in C++: the compiler script `xloil-c++` and a first add-in |
| `tests/` | builds and runs xlOil's own unit tests; `ComTest.cpp` tests `thisApp().com()` |
| `python/driver/` | the .xll that authors copy (`xloil_addin.cpp`), its two example files, and test add-ins |
| `env.sh`, `build-core.sh`, `build-host.sh`, `python/build-python.sh` | the build. `XLOIL_WORK` holds the sources, `XLOIL_OUT` the result, `OPT` is `-O1` |

The other sources are at xlOil's own submodule commits: spdlog `100f3004`, tomlplusplus `30172438`, CTPL `437e135d`. The
result has `libxloil_core.so`, `libxloil_host.so` (the host layer), `libxloil_python.so`, the plugins `xlOil_Functions.so`, `xlOil_Utils.so` and
`xlOil_SQL.so`, xlOil's own test add-in `TestAddin.xll`, `kit/`, the folder for authors in Python, and `kit-cpp/`, the one for authors in C++. Python is
whatever `python3-config` belongs to; `kit/` works with that version only.

`xlOil.xll` under its own name is xlOil's core with the plugins, as on Windows: SQL and Utils, and Python where `xlOil.py` is beside it, unless
`xlOil.ini` names others. Under another name it is a Python add-in that loads the .py of that name. With `WorkbookModule="*.py"` in the ini
file, a workbook brings the Python file of its own name, as on Windows.

## The licence

xlOil is under the Apache License 2.0, and so is what we changed or reworked from it: the patches here, `host/`, `python/host/` and `shim/`. Our own
samples are MIT, like the rest of this repository. What the licence asks, and who does it:

- its text and Steven Cunnane's copyright notice: `LICENCES.txt` in each package, written by `migration/linux-licences.py`. xlOil has no NOTICE file.
- a note in each changed file: the same script writes it into the headers and Python files of the packages. Changes to files that are only
  compiled are the patches.
- the name: the packages say that they are not a release of xlOil.

xlOil's sources hold code of NumPy (`NumpyDatetime.cpp`) and IPython (`_superreload.py`), both under the BSD licence. Their texts are in `LICENCES.txt` too.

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

Every use of COM in xlOil and what stands in for it: [COM.md](COM.md).

| xlOil | On Linux |
|---|---|
| xlOil-Dynamic: machine code for each registered function | `linux_dynamic.cpp`, `gen_stubs.py`: exported functions made beforehand, 256 for each number of arguments up to 8, 32 for each up to 32 |
| RTD server over COM | `linux_rtd.cpp`: the `DnaCalcRtd*` exports that `calc-xll-host` asks (`src/rtd.rs`). Async and streaming functions and `RtdServer` go through it |
| Application, Workbook, Worksheet, Range over COM | `linux_app.cpp`: the C API function `xlDnaObject`, in commands and events and, to read, in worksheet functions |
| Other members of Excel's objects | in C++ `HostObject` (`shim/xloil/HostObject.h`) calls them by name, in Python what `to_com()` gives (`python/host/_host_com.py`). `thisApp().com()` has Excel's classes (`excel_classes.h`, made by `cargo xtask object-library --cpp`), with clang as on Windows |
| `Application.Run` | the same call: macros, commands and functions of any add-in |
| Functions of one workbook, written into its VBA project | the same, by xlOil's own sources, when macros run Unguarded and the person allows changes of macro code. Otherwise functions of the add-in that all workbooks see: [COM.md](COM.md), section 3 |
| Status bar | `Application.StatusBar` |
| Events over COM | `linux_app.cpp`, from `xlDnaObject`; `AfterCalculate` from the C API. `WorkbookAfterClose`, `WorkbookRename` and those of add-ins being installed never fire |
| Excel's main thread through a hidden window | `linux_thread.cpp`: a queue, and the host's doorbell `DnaCalcPostMacro`. Each add-in has its own hidden commands, so that the host knows who works |
| Directory watching | `linux_files.cpp`: inotify. It loads a saved Python file again |
| Plugins and settings files | `linux_plugins.cpp`: `<add-in>.ini` from `XLOIL_SETTINGS_DIR`, `$XDG_CONFIG_HOME/xlOil` (or `~/.config/xlOil`), or beside the .xll. `Plugins`, `LogLevel`, `LogFile`, `LogMaxSize`, `LogNumberOfFiles` and `DateFormats` hold |
| Log window and debugger output | `shim/linux_log.cpp`: standard error, or the log file. `XLOIL_LOG=1` shows information and debugging lines too |

Python starts once in a process and is never ended, because numpy can't start twice. An add-in that is closed gives back its functions,
events and live data; the last one leaves Python waiting.

`ExcelGUI` is a Python class here (`python/host/_host_ribbon.py`): it calls the functions that the ribbon's XML names and gives the host the
finished XML through `xlDnaRibbon`, in a macro of the XLL that the ribbon belongs to (`linux_ribbon.cpp`).

Pictures in cells (`insert_cell_image`, with `xloil.matplotlib` and `xloil.pillow`) are `python/host/_host_image.py`. In Excel the picture is put there while the function
runs, here as soon as the calculation has ended, because a function can't change the workbook. `excel_callback` in a worksheet function
waits for the same moment, as in Excel, where COM is busy until then (`PyRunLater.cpp`).

Not there: a Qt or Tk window in a pane (`attach_pane`), and whatever an add-in asks of Windows itself, such as
`ctypes.windll`. In C++ a pane is empty, because its content on Windows is a COM control.

A macro workbook that xlOil saved holds a module with a VBA function for each of its Python functions, `xlOil__linked__` or, from an older version,
`xlOil_AutoGenerated`. xlOil writes it again when the workbook opens, on Windows and here, if it may change macro code. If it may not, the
module's functions stand before the add-in's, and their cells show `#VALUE!`. Allow it, delete the module, or leave the workbook's macro security Off.

## Compared with Excel

xlOil's test workbooks hold the values that Excel for Windows saved. `cargo test -p dnacalc --test cli -- --ignored xloils_` calculates them:

| Workbook | Equal | The others |
|---|---|---|
| `TestSQL.xlsx` | 57 of 59 | the name of a kept database, which is new each time |
| `TestUtils.xlsx` | 453 of 501 | 47 are sorted random numbers, one a name |
| `TestTestAddin.xlsx` (C++) | 22 of 25 | `testTranspose` |
| `PythonTest.xlsx` | 159 of 183 | file names, Windows paths, thread numbers, faults of the older xlOil that saved the file, and one date (`D91`) |

The original xlOil 0.22.1 ran in Excel 16.0.20729 on 26 December 2026 (Python 3.12, pandas 2.3.3). Every formula cell and every cell that a result spilled
into was compared with ours, numbers by their bits:

| Workbook | Equal | The others |
|---|---|---|
| `TestSQL.xlsx` | 57 of 59 | the last letter of a kept database's name: it counts how often the cell was calculated |
| `TestUtils.xlsx` | 482 of 544 | one such letter, one `RAND()`, and the 60 sorted numbers that come after it |
| `PythonTest.xlsx` | 219 of 236 | 5 such letters, 3 thread numbers, 6 cells about a file that the workbook names with a backslash, the product code and its check, and the check of all |
| `TestTestAddin.xlsx` (C++, built with Visual C++ from the same commit) | all that were looked at: `testTranspose` gives the transpose in both, and not the values saved in the file | |
| `PythonTestAsync.xlsm`, without the old module | 18 of 23 | two times of the day, a check of one, and the workbook's name in two |

`D91` is `0x1.2aaaaaaaa0000p-2` in both. The value saved in the file is from an older version. With pandas 3.1.2 the original fails on columns of text; ours was run with 3.0.5.

## Changes that would help xlOil itself

They are in the patches and have nothing to do with Linux:
- `rtd.subscribe` started a topic's task again for each cell that asked for it.
- A Python module of a second add-in was counted as the core's, so closing that add-in didn't end it.
- `RtdAsyncManager` held its lock while it called the server.
- `RegisterLambda` with a lambda that takes `FuncInfo` first is ambiguous for g++ and clang.
- A function of `StaticRegister.h` with a `FPArray` argument that it changes in place needs the type `K%` and Excel's rules for it.
