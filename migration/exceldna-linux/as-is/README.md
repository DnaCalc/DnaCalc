# Windows add-ins as they are, on Linux and in a browser: an experiment

Govert's question of 25 December 2026: most Excel-DNA add-ins are managed code beside or inside the native Excel-DNA `.xll`.
Can our Linux or browser host use that .NET assembly as it is? Can we tell beforehand when it would be a problem? Does it
matter whether it was built for .NET Framework or .NET?

## Answers

1. **As it is: yes, for most of what functions do.** The files a Windows build makes were put beside our native host, renamed to
   `<name>.xll`, with our `ExcelDna.Integration`, `Loader` and `ManagedHost` in place of the Windows ones.
2. **.NET Framework or .NET: it hardly matters.** Excel-DNA's own samples (commit `ba5732c7`), compiled with the official Windows
   packages and run against `../samples.json`: 17 of 20 work as `net472`, 19 of 22 as `net6.0-windows`. The rest failed when
   recompiled too: `RtdPerformance` (two, their projects register no function) and `GetInfoFunctions` (`GET.CELL`, there since).
   `WldMr.Excel.Functions` 1.3.3 from NuGet (F#, `net48` and `net6.0-windows`) gives the same answers from both.
3. **Beforehand: `check/` tells most of it**, without running the add-in. It follows the calls from each function and names
   what isn't there. It doesn't see what is found by name at run time, or what our C API lacks.
4. **In a browser** .NET's WebAssembly runtime loads and runs the `net48` and `net472` assemblies too. Tried under Node by calling the
   functions, not in DNA Calc's page.

## What differs between the two

| | |
|---|---|
| Built for .NET 6 or later | The Windows package writes `RollForward="LatestMinor"`, so only that version of .NET will do. With `DOTNET_ROLL_FORWARD=LatestMajor` a newer one is taken. |
| Built for .NET Framework | A NuGet library's .NET Framework edition can be only a pointer to `System.X`, and .NET's `System.X` points back (`System.Configuration.ConfigurationManager`). That library has to be replaced by its .NET edition. The checker finds such circles. |
| | `AppDomain.CreateDomain`, `Thread.Abort`, `BeginInvoke` of a delegate, `BinaryFormatter`, remoting, WCF servers and `System.Web` are gone, on Windows too. |
| | A Visual Basic library has its own `My.Computer` and `My.Application`, whose base classes .NET on Linux lacks. Functions work; code that asks the assembly for all its types throws. |
| Either | WinForms, WPF, `System.Drawing`, the registry, COM servers, Windows libraries, `Marshal.ReleaseComObject`: not off Windows. |

## What became of it

It is part of DNA Calc now, under the setting Windows compatibility: `docs/architecture/WINDOWS_COMPATIBILITY.md`. The Windows `.xll` itself is
read (`crates/calc-addin-host/src/windows_addin.rs`), and Excel's objects have the add-in's COM interfaces
(`crates/calc-object-model/dotnet/ComFace.cs`), events included. Not in it: Office's own library (`office.dll`) and `Marshal.ReleaseComObject`.
The checker below is still a program of its own; DNA Calc looks only at the names an add-in uses.

## Files

`check/`: `dotnet run -- <Microsoft.NETCore.App.Ref/.../ref/net10.0> <our ExcelDna.Integration.dll> <add-in.dll>... [-v]`, full paths. A function
without `[ExcelFunction]` isn't counted. `run.py`: the samples against `samples.json`; its folders are those of the
trial. `unpack.py <xll> <folder>`. The add-in with a report macro is `../windows-addin/`.
