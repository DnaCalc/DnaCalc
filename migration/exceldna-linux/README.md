# Excel-DNA on Linux (dc-viod1)

Excel-DNA (zlib licence, github.com/Excel-DNA/ExcelDna) built for Linux: an ELF native host that starts CoreCLR through
hostfxr and runs the unchanged managed loader, so an add-in written with plain `[ExcelFunction]` methods registers through
`xlfRegister` in the Linux C API dispatcher (`calc-xll-host`) and calculates in DNA Calc and in a calc-hosting session.

For who writes an add-in: [LINUX_ADDINS.md](../../docs/architecture/LINUX_ADDINS.md). This page is for who changes the port.

The source is the branch [`linux`](https://github.com/Excel-DNA/ExcelDna/tree/linux) of the Excel-DNA repository, public since
24 December 2026 and not merged (owner's decision). `after-93f1228.patch` holds what we changed since; it goes to the branch
when the owner pushes next. This directory holds the build glue and the test add-in.

## Build and test

`migration/linux-addins.sh build exceldna` and `... test exceldna` do all of this from nothing, with the samples. By hand:

```
migration/exceldna-linux/build.sh            # EXCELDNA_SRC (default ~/projects/ExcelDna), EXCELDNA_OUT (default ~/work/exceldna-linux-build)
EXCELDNA_LINUX_BUILD=~/work/exceldna-linux-build cargo test -p calc-xll-host   --test exceldna_linux -- --ignored --test-threads=1
EXCELDNA_LINUX_BUILD=~/work/exceldna-linux-build cargo test -p calc-addin-host --test exceldna_linux -- --ignored --test-threads=1
```

Needs a .NET 6+ runtime (Microsoft.NETCore.App; found through `DOTNET_ROOT`, `/etc/dotnet/install_location`, `~/.dotnet`,
`/usr/lib/dotnet`, ...) and the .NET SDK to build. The tests are `#[ignore]`d in a default run; they are never reported as
passed without the build.

Output directory: `ExcelDnaTest.xll` (the ELF host, renamed: the loader finds `ExcelDnaTest.dna`, `ExcelDna.ManagedHost.dll` and
the add-in beside it), `ExcelDna.ManagedHost.dll`, `ExcelDna.Loader.dll`, `ExcelDna.Integration.dll`,
`ExcelDnaTestAddIn.dll`, `ExcelDnaTest.dna`.

## Porting plan, per assembly and native module

| Part | Windows today | On Linux |
|---|---|---|
| `ExcelDna.Host` / `Host.Shared` (native loader) | `LoadLibrary` of hostfxr via nethost, PE resources, `MessageBox`, x64 `jmp` table `exports64.asm`, `XLCALL32.DLL` `LPenHelper`, `DllMain`, temp dir, `.dna` reader for the add-in name | **`ExcelDna.Host.Linux/host_linux.cpp` + `exports.S`**: `dlopen` of `libhostfxr.so` (own search replacing nethost), generated runtimeconfig (or `<addin>.runtimeconfig.json` beside the .xll), the same `XlAddInExportInfo`, `f0..f9999` exports as a GAS `.rept` jump table, `LPenHelper` reports failure, errors to stderr, `-z nodelete` instead of the `LockModule` self-load. Built against `calc-xll-abi/include/xlcall.h`; `DnaCalcBindMdCallBack12` is the Excel12 entry the dispatcher binds before `xlAutoOpen`, forwarded to the managed `SetExcel12EntryPt`. |
| `ExcelDna.ManagedHost` | UTF-16 paths, `AssemblyDependencyResolver(<xll>)` | UTF-8 paths on Linux; the resolver is pointed at the ManagedHost assembly (an ELF host is not a managed component) |
| `ExcelDna.Loader` | thunk table, `XlCallImpl` (`XLCALL32`, `kernel32`) | unchanged; the two `DllImport`s fail as `DllNotFoundException` and are already caught (`xlCallVersion = 12`); open errors go to stderr |
| `ExcelDna.PackedResources` | PE resources (packed assemblies, .dna) | no resources off Windows: loading is from files beside the .xll (`Pack="false"`) |
| `ExcelDna.Integration` | WinForms log window, Win32 sync window on the Excel message loop (RTD update, `QueueAsMacro`), ribbon/command bars/COM add-ins (Excel COM, `System.Drawing`), registry diagnostics settings, `GetCurrentThreadId`/window handle lookup | fenced by `OperatingSystem.IsWindows()` with the Windows-only types behind `NoInlining` wrappers (the JIT would otherwise fail on the missing `System.Windows.Forms`): diagnostics settings from `EXCELDNA_DIAGNOSTICS_*` only, no log window (listener writes stderr), `SynchronizationManager` reports not installed, the ribbon goes through `CustomUI/HostRibbon.cs` instead of COM, no main window handle |
| `ExcelDnaUtil.Application` | COM | the library that `cargo xtask object-library` writes (package `DnaCalc.Excel.AddIn`; `DnaCalc.Excel` is another one, for programs that use DNA Calc as a library), over the C API function `xlDnaObject` |
| Ribbon (`ExcelRibbon`), `MenuName`/`MenuText` | yes | yes, through `xlDnaRibbon` (after-93f1228.patch); pictures as bytes, not `System.Drawing` |
| Custom task panes (`CustomTaskPaneFactory`) | COM, any user control | with a user control of `DnaCalc.Forms`, `WebView2` in it too: `CustomUI/HostTaskPanes.cs` (after-93f1228.patch), docs/architecture/CUSTOM_TASK_PANES.md |
| Macros that an add-in queues, in a browser | a window message | at the end of the command that queues them (after-93f1228.patch) |
| COM server | Windows | **not available** |
| IntelliSense | an add-in that draws over Excel | not needed: DNA Calc shows the descriptions itself (docs/architecture/ADDIN_INTELLISENSE.md) |
| RTD (`ExcelRtdServer`, `ExcelAsyncUtil.Run`/`Observe`) | COM class factory + registry, `IRtdServer` called by Excel, `UpdateNotify` posted to Excel's main thread | **done (dc-5rwgm)**: the host drives the add-in's own server objects through `DnaCalcRtd*` exports of the .xll (below) |
| Packing (`ExcelDnaPack`, `CreateExcelAddIn` tasks) | embeds the managed host into a copy of the .xll | the `PackExcelAddInLinux` MSBuild task appends the files to the ELF host (below); `CreateExcelAddIn` not ported (the project supplies its `.dna`, stored as `<packed name>.dna`) |

The managed assemblies are the Windows `net6.0-windows` build (dynamic registration, the shipping configuration) compiled on
Linux with `EnableWindowsTargeting` and run on `Microsoft.NETCore.App`; only the WinForms/Win32 code paths are unreachable.

## Evidence

See the dc-viod1 close note: `cargo test -p calc-xll-host --test exceldna_linux -- --ignored` (registration of seven
UDFs, numbers, text, ranges in, arrays out, errors, optional arguments, object-typed argument kinds, recalculation) and
`cargo test -p calc-addin-host --test exceldna_linux -- --ignored` (the add-in set loads the add-in and calls it).
One library of 26 cells was compared with Excel for Windows on 23 December 2026: 21 are equal to the last bit; the others
need the registry, a Windows library or COM, or answer later.

## .dna options (done)

The native host reads the root tag of `<add-in>.dna`: `Name` (the add-in manager's name, `xlAddInManagerInfo12`), `RuntimeVersion` (major, floor 6),
`RuntimeFrameworkVersion`, `RollForward` (Linux default `LatestMajor` when absent) and `CustomRuntimeConfiguration` (a runtimeconfig.json beside the .xll).
Tests: `exceldna_linux` (Name) and `exceldna_linux_options` (`RollForward="Disable"` with framework 6.0.0 refuses to start on a newer-only runtime). Do not export `DOTNET_ROLL_FORWARD` for the options test.

## Packing (done)

The `PackExcelAddInLinux` MSBuild task (`Source/ExcelDna.AddIn.Tasks.Linux`, a small net10.0 assembly of its own) appends the managed
assemblies, the add-in assembly, its copy-local managed dependencies and the `.dna` to the ELF host, with a trailer. At start the host unpacks
them into its temp directory and links a `<name>.xll` there to the real file, so the managed loader's "beside the .xll" lookups and the
dispatcher's module identity both work. The add-in project runs it after Build: import `Source/ExcelDna.Host.Linux/ExcelDna.AddIn.Linux.targets`
(properties `ExcelDnaLinuxHost`, `ExcelDnaLinuxTasks`, `ExcelDnaLinuxManaged`, `ExcelDnaLinuxDna` (default `<Project>-AddIn.dna`, as on Windows),
`ExcelDnaLinuxPackedName`, `ExcelDnaLinuxPackDependencies`; output `$(OutDir)packed/<name>.xll`). `build.sh` does so and copies the result to
`packed/ExcelDnaTestAddIn.xll`; test `a_packed_exceldna_addin_is_one_file` loads that one file and calculates.

## Open

- Windows regression build of the edited sources (`ExcelDna.sln`, all TFMs) and the Excel-DNA test suite: not run here.
- Native async (`ExcelAsyncHandle`) works; RTD-based async and `ExcelRtdServer` work through the RTD section below.
- `QueueAsMacro` (dc-f3f0p): the add-in registers `SyncMacro_<guid>` (xlfRegister type 2) at xlAutoOpen and rings the host's doorbell
  (`DnaCalcPostMacro`, bound by the host through `DnaCalcBindPostMacro`) from any thread. The host runs the macro on its own thread, in a
  command frame, when the composition calls `XllHost::run_queued_macros` (as Excel runs it once idle). A host without a doorbell gets the
  actions on a pool thread (XlCall refuses there). In the app, and in `dnacalc run --macro`, the macro works on the open workbook.
- NuGet: `Package/ExcelDna.AddIn.Linux` (`dotnet pack -p:ExcelDnaLinuxBuild=<build dir>`) carries the targets (auto-imported), the host `.so` (`runtimes/linux-x64/native`), the managed assemblies and the packing task; `build.sh` packs it into `$OUT/nupkg` and builds `package-addin/` with one PackageReference to it (test `an_addin_built_from_the_nuget_package_packs_itself`). The Windows package's `CreateExcelAddIn`/`ExcelDnaPack` tasks stay Windows-targeted. Not done: publishing the package, a per-RID host for linux-arm64, and the host `.so` built by MSBuild rather than by `build.sh`'s g++ (bead dc-viod1).

## RTD without COM (dc-5rwgm, done)

`xlfRtd` reaches the host's one RTD client (`calc_xll_host::rtd`, shared with the COM transport on Windows). Off Windows its
servers are the add-ins' own: for a ProgID the client asks each loaded .xll's `DnaCalcRtdCreate`, then calls the server as
Excel calls an `IRtdServer` (`DnaCalcRtdServerStart`, `...ConnectData`, `...RefreshData` under the 2,000 ms throttle after
`UpdateNotify`, `...Heartbeat`, `...DisconnectData`, `...ServerTerminate` with the last topic); the module doc of
`crates/calc-xll-host/src/rtd.rs` gives the C ABI. The host binds `DnaCalcBindRtd(1)` before `xlAutoOpen`. On the Excel-DNA
side (`linux` branch) `LinuxRtd` registers the managed table with the native host; `RtdRegistration.TryRTD` offers the
server object under its fresh `RtdSrv_` ProgId instead of registering a class factory; `UpdateNotify` goes straight to the
host's callback. An application drives it as the engine harness does: `AddinHost::enable_rtd`, the session's RTD connector,
`poll_rtd` between turns, `update_rtd` for each input, the replacement calls when a formula is replaced.

Tests: `cargo test -p calc-addin-host --test exceldna_linux_rtd -- --ignored` (test add-in `addin/Rtd.cs`: an Observe UDF
counting ticks, Run, an `ExcelRtdServer` with two topics and disconnect, errors in servers; each scenario in its own process).

Samples: `EXCELDNA_OUT=<build> python3 migration/exceldna-linux/samples.py` copies each Excel-DNA sample that uses RTD or
async from a read-only clone of github.com/Excel-DNA/samples (`EXCELDNA_SAMPLES`) and builds it as a Linux add-in
(`<build>/samples/build.tsv`); `cargo test -p calc-addin-host --test exceldna_linux_samples -- --ignored --nocapture` runs
the cases of `samples.json` and writes `<build>/samples/run.tsv`.
