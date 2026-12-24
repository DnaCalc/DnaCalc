# Add-ins in DNA Calc

Excel add-ins give a workbook more functions, buttons and panels. DNA Calc loads many of them without Excel. Whether yours loads
depends on how it was made and on where you run DNA Calc.

## Which add-ins load where

| Add-in | Windows app | Linux app | Browser |
|---|---|---|---|
| VBA add-in (`.xlam`, `.xla`) | Yes | Yes | Yes |
| XLL add-in, as built for Windows (`.xll`) | Yes | No | No |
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

An `.xll` file is a Windows program, so it cannot run on Linux or in a web page. Its source code often can. If you have the source, or
know who wrote the add-in, it can be built again:

- **C and C++** add-ins that use Excel's C API are built again with the header files from DNA Calc: for Linux as a shared library
  (`.so`), for the browser as a `.wasm` file.
- **Excel-DNA** add-ins in C# are built again with the
  [`linux` branch of Excel-DNA](https://github.com/Excel-DNA/ExcelDna/tree/linux). That branch is a trial and not part of an Excel-DNA
  release yet.

Functions that only calculate usually work unchanged. Code that uses the Windows registry, Windows libraries, or Excel through COM does
not work after it is built again, and has to be changed.

[DNA Calc on Linux](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/LINUX.md) goes from installing the Linux app to a first add-in of your own.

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

- Of an Office Add-in the functions and task panes work, and its ribbon buttons that open a pane or run a function are listed in
  the Add-ins window, not on the ribbon. Its dialogs and signing in do not work. In the Windows app Office Add-ins are new and tried little.
- The commands of an XLL add-in that was built again for Linux or the browser are run from the Add-ins window. Its own ribbon buttons and
  menus do not appear. The first Omarchy release, 0.1.0, has only the functions of such an add-in.
- Ribbon buttons of a VBA add-in do not appear. Its functions work.

If you write add-ins, the [developer pages](https://dnacalc.com/developers/addins/) have the tests and what they cover.
