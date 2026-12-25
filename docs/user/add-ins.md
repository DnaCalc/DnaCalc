# Add-ins in DNA Calc

Excel add-ins give a workbook more functions, buttons and panels. DNA Calc loads many of them without Excel. Whether yours loads
depends on how it was made and on where you run DNA Calc.

## Which add-ins load where

| Add-in | Windows app | Linux app | Browser |
|---|---|---|---|
| VBA add-in (`.xlam`, `.xla`) | Yes | Yes | Yes |
| XLL add-in, as built for Windows (`.xll`) | Yes | Some, with [Windows compatibility](#windows-compatibility) | No |
| XLL add-in, built again for Linux or the browser | No | Yes | Yes |
| COM add-in | Yes | No | No |
| Office Add-in (JavaScript) | Yes | Yes | Yes |

If you don't know which kind you have, look at the file:

- **VBA add-in.** A workbook saved as an add-in. The file ends in `.xlam` or `.xla`.
- **XLL add-in.** A program for Windows. The file ends in `.xll`. Add-ins made with Excel-DNA, with C or C++ and with xlOil are of this
  kind.
- **COM add-in.** A program that an installer registers with Windows, often with a tab of its own on the ribbon. There is no single
  file to choose.
- **Office Add-in.** A small web application from the Office store or from your company. DNA Calc takes it as a `.zip` file with its
  `manifest.xml`. In the Windows and Linux apps you can also choose the `manifest.xml` in the add-in's own folder.

## An XLL add-in on Linux or in the browser

An `.xll` file is a Windows program, so it cannot run on Linux or in a web page. Its source code often can. (On Linux you can also
[try the file you have](#windows-compatibility), if it was made with Excel-DNA.) If you have the source, or
know who wrote the add-in, it can be built again:

- **C and C++** add-ins that use Excel's C API are built again with the header files from DNA Calc: for Linux as a shared library
  (`.so`), for the browser as a `.wasm` file.
- **Excel-DNA** add-ins in C# are built again with the
  [`linux` branch of Excel-DNA](https://github.com/Excel-DNA/ExcelDna/tree/linux). That branch is a trial and not part of an Excel-DNA
  release yet.

Functions that only calculate usually work unchanged. Code that uses the Windows registry, Windows libraries, or Excel through COM does
not work after it is built again, and has to be changed.

[DNA Calc on Linux](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/LINUX.md) goes from installing the Linux app to a first add-in of your own.

## Windows compatibility

On Linux you can use DNA Calc in two ways:

- **Portable**, the normal way. You use add-ins that were made for Linux or built again for it. What works is what our pages say,
  and it stays that way from one version to the next. Choose this if you make add-ins for DNA Calc.
- **With Windows compatibility.** You have an add-in that was made for Windows, and you want to try it as it is. DNA Calc does its
  best: it takes the parts of the add-in that can run here and stands in for some of what Windows would give them. It may work, work in part, or not work, and
  that can change with each version, in both directions. Windows has something like it, to run an old program "as if on Windows XP".

It is off until you turn it on, for one add-in at a time: choose the add-in in the Add-ins window, tick **Windows compatibility** and press **Load**. DNA Calc remembers it. On the
command line it is `--windows-compatibility`.

A **VBA add-in** (`.xlam` or `.xla`) with it finds Windows paths and stand-ins for some of Windows' own functions, as
[a workbook's macros do](macros.md#windows-compatibility).

An **`.xll`** runs with it if it was made with **Excel-DNA**, for .NET Framework 4 or for .NET 6 and later. You need
[.NET 10 or later](https://dotnet.microsoft.com/download) on your computer. Of 21 examples of Excel-DNA's own, 20 work as their Windows files.
Functions, live data, commands and most work with cells do. Windows and dialogs of Windows Forms or WPF, the registry and Windows'
own libraries do not. When you load the add-in, DNA Calc names what it noticed of these. An `.xll` written in C or C++ cannot run this way.

Windows compatibility gives an add-in no extra rights. [Macro security](macros.md) still decides what it may do, and an XLL needs
**Unguarded**. In the Windows app the setting does not exist, because everything there runs as it was built. In the browser it does
not exist yet.

## Load an add-in

1. Check [macro security](macros.md), the setting that decides how much macros and add-ins may do. In the browser every add-in needs
   **Guarded**, and so does an Office Add-in everywhere. In the Windows and Linux apps, an XLL or COM add-in needs **Unguarded**, because it is a program that runs with all your
   rights. A VBA add-in loads there at any level: choosing it is your permission, and it runs as at Guarded unless the level is
   Unguarded.
2. Choose **File**, **Options**, **Add-ins…**.
3. Add the add-in's file, or pick a COM add-in from the list. DNA Calc says what the add-in may reach and asks you first when it cannot
   tell where the file came from.

The same window lists the add-ins you have, turns them off, and says why one did not load. For a kind that does not load where you are, it
gives the reason.

## What does not work yet

- Of an Office Add-in the functions, task panes and ribbon buttons work. Its dialogs and signing in do not work. In the Windows app Office Add-ins are new and tried little.
- An XLL add-in that was built again for Linux or the browser has its own buttons on the ribbon, except pictures and parts that need
  Windows. Its commands are in the Add-ins window too. The first Omarchy release, 0.1.0, has only the functions of such an add-in.
- Ribbon buttons of a VBA add-in do not appear. Its functions work.

If you write add-ins, the [developer pages](https://dnacalc.com/developers/addins/) have the tests and what they cover.
