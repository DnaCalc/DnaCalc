# Windows add-ins as they are, on Linux and in a browser: an experiment

Govert's question of 25 December 2026: most Excel-DNA add-ins are managed code beside or inside the native Excel-DNA `.xll`.
Can our Linux or browser host use that .NET assembly as it is? Can we tell beforehand when it would be a problem? Does it
matter whether it was built for .NET Framework or .NET? **Nothing here is part of DNA Calc or of the packages.**

## Answers

1. **As it is: yes, for most of what functions do.** The files a Windows build makes were put beside our native host, renamed to
   `<name>.xll`, with our `ExcelDna.Integration`, `Loader` and `ManagedHost` in place of the Windows ones.
2. **.NET Framework or .NET: it hardly matters.** Excel-DNA's own samples (commit `ba5732c7`), compiled with the official Windows
   packages and run against `../samples.json`: 17 of 20 work as `net472`, 19 of 22 as `net6.0-windows`. The rest fail when
   recompiled too: `RtdPerformance` (two, their projects register no function) and `GetInfoFunctions` (`GET.CELL`).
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

## Excel's objects

`(Application)ExcelDnaUtil.Application` is a cast to a COM interface: the interop library's, or a copy that the compiler embedded in the
add-in. Without COM these are ordinary interfaces. `ComFace.cs` makes an object that implements the ones the add-in
has and sends each call by its member's name to DNA Calc's object library, as `dynamic` does. With it `probe/` (a report macro with
`Range`, `Cells`, `Font`, `UsedRange`, `WorksheetFunction`, `Worksheets.Add`, `foreach`) gives the right sheet in all four builds:
`net472` and `net6.0-windows`, interop types embedded or not. Without it no build does.

Not in it: events, `ref` arguments, Office's own library (`office.dll`), and `Marshal.ReleaseComObject`, which ends the macro.

To try it: add `ComFace.cs` to the project that `cargo xtask object-library` writes; let `Application.Connect` return
`object`, `ComFace.Of(new Application(0))`; in `ExcelObject.Simple` use `ComFace.Behind(value) is ExcelObject held`; and give
`ExcelObject` this member:

```csharp
public override bool TryConvert(ConvertBinder binder, out object result) { result = ComFace.Of(this); return binder.Type.IsInstanceOfType(result); }
```

## If one of these is wanted

1. Take the Windows `.xll` itself: `unpack.py` reads the assemblies and the `.dna` out of it (resources, some with LZMA). The host
   would keep them in its temporary folder, as it does for our own packed add-ins, and allow a newer .NET.
2. The checker as a command, which says how many functions will work.
3. `ComFace` in `DnaCalc.Excel`, with events.

## Files

`check/`: `dotnet run -- <Microsoft.NETCore.App.Ref/.../ref/net10.0> <our ExcelDna.Integration.dll> <add-in.dll>... [-v]`, full paths. A function
without `[ExcelFunction]` isn't counted. `run.py`: the samples against `samples.json`; its folders are those of the
trial. `unpack.py <xll> <folder>`. `probe/`: `-p:Embed=false` for interop types that are not embedded.
