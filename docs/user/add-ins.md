# Add-ins in DNA Calc

Excel add-ins give a workbook more functions, buttons and panels. DNA Calc loads many of them without Excel. Whether yours loads
depends on how it was made and on where you run DNA Calc.

## Which add-ins load where

| Add-in | Windows app | Linux app | Mac app | Browser |
|---|---|---|---|---|
| VBA add-in (`.xlam`, `.xla`) | Yes | Yes | Yes | Yes |
| XLL add-in, as built for Windows (`.xll`) | Yes | Some, with [Windows compatibility](#windows-compatibility) | No | No |
| XLL add-in, built again for Linux, the Mac or the browser | No | Yes | Yes | Yes |
| COM add-in | Yes | Some made with .NET, as a trial with [Windows compatibility](#windows-compatibility) | No | No |
| Office Add-in (JavaScript) | Yes | Yes | Yes | Yes |

If you don't know which kind you have, look at the file:

- **VBA add-in.** A workbook saved as an add-in. The file ends in `.xlam` or `.xla`.
- **XLL add-in.** A program for Windows. The file ends in `.xll`. Add-ins made with Excel-DNA, with C or C++ and with xlOil are of this
  kind.
- **COM add-in.** A program that an installer registers with Windows, often with a tab of its own on the ribbon. There is no single
  file to choose. On Linux you choose its `.dll` yourself.
- **Office Add-in.** A small web application from the Office store or from your company. DNA Calc takes it as a `.zip` file with its
  `manifest.xml`. In the Windows, Linux and Mac apps you can also choose the `manifest.xml` in the add-in's own folder.

## Add-ins that need .NET on Windows

Many add-ins, such as those made with Excel-DNA, are written for .NET, Microsoft's free runtime. Those for .NET Framework 4 work on every
Windows PC. Those for .NET 6 or later need the [.NET Desktop Runtime](https://dotnet.microsoft.com/download) (x64) of the version they
were made for. If it is missing, the add-in shows a message that names the version, and does not load.

We recommend Microsoft's installer for the whole PC. Windows Update can then keep .NET up to date, and Excel finds it too. If you may
not install for the whole PC, a .NET in your own folder (`%LOCALAPPDATA%\Microsoft\dotnet`) also works in DNA Calc. With Microsoft's `dotnet-install`
script, install both parts: `-Runtime dotnet` and `-Runtime windowsdesktop`. DNA Calc looks for the
version that the add-in needs on the whole PC first, then in your folder. Excel looks only on the whole PC, so the same add-in may not load
there.

DNA Calc can run one version of .NET 6 or later at a time, as Excel can. The first add-in you load decides which. If another add-in then needs a
version that does not go with it, it shows a message and does not load.

## Models with a clock, in Excel

A model that you make on the [Model map](README.md) can have a clock: it counts ticks, and the model moves on with each one. DNA Calc has
that clock built in, on every system. In the workbook it is one formula, `=RTD("DnaCalc.Clock",…)`, on the worksheet Time. Everything
else in the model is ordinary formulas.

Excel for Windows runs the same model once it knows the clock. We tried three models with loops in it, and each tick gave the same values
as DNA Calc, to the last bit. The clock for Excel is a small add-in, `DnaCalc.Clock.xll`. DNA Calc's
Windows installer puts it in DNA Calc's folder (`%LOCALAPPDATA%\Programs\DNA Calc`) and tells Excel where it is, so there is nothing more to
do. To give a model to someone without DNA Calc, send them that file too. They open it once in Excel, with File, Open, and from then
on Excel starts the clock by itself. It needs no administrator rights, only counts, and never reads a workbook.

- **The tick shows `#N/A`.** Excel looked for the clock before it was there, for example because the workbook was already open. Press
  Ctrl+Alt+F9 and wait a few seconds. If it stays, close the workbook and open it again.
- **The model runs slowly.** Excel fetches live data once in two seconds, unless you change that, so the model makes one step in two
  seconds. In Excel's macro editor (Alt+F11), type
  `Application.RTD.ThrottleInterval = 50` in the Immediate window and press Enter. That is the time in milliseconds, for all live data in
  Excel, and Excel remembers it. With 0 there is no wait, and our models made 15 to 20 steps a second. No tick is left out, however slow Excel is: the clock waits until Excel has taken the last one.
- **To start, pause or step it in Excel**, change the cells on the worksheet Time: `Running` to TRUE or FALSE, `Steps by hand` or `Starts
  again` to one more.
- **Keep calculation on automatic.** With manual calculation, ticks go by that Excel never calculates, and the model is then wrong.
- **To remove it**, clear its tick in Excel's Add-ins window, or uninstall DNA Calc.
- It is for 64-bit Excel.

## Uncertain inputs, in Excel

The function `=DNACALC.UNCERTAIN(name, low, most likely, high, run)` gives the value of an uncertain input in one run of a model. DNA Calc
has it built in. For Excel on Windows it is a small add-in, `DnaCalc.Uncertain.xll`, in DNA Calc's folder
(`%LOCALAPPDATA%\Programs\DNA Calc`). Open that file in Excel with File, Open to use it until you close Excel, or add it under File, Options, Add-ins, Go to
have it every time. Both give the same values.

To try a model many times, let the inputs read the number of the run:

1. Type 0 in a cell, for example B1. It is the number of the run, and with 0 every input has its most likely value.
2. In place of a price of 40, type `=DNACALC.UNCERTAIN("Price", 36, 40, 44, $B$1)`. Do the same for the other uncertain inputs, each with a name of
   its own.
3. Put the numbers 1 to 500 in a column. One row higher and one column to the right, refer to the result.
4. Select both columns and choose Data, What-If Analysis, Data Table, with B1 as the column input cell. Each row is now one run.

A run gives the same values each time, so the results only change when the model does. In DNA Calc's [What-if view](README.md) you don't need
these steps: there, inputs stay plain numbers.

## An XLL add-in on Linux, on a Mac or in the browser

An `.xll` file is a Windows program, so it cannot run on Linux, on a Mac or in a web page. Its source code often can. (On Linux you can also
[try the file you have](#windows-compatibility), if it was made with Excel-DNA.) If you have the source, or
know who wrote the add-in, it can be built again:

- **C and C++** add-ins that use Excel's C API are built again with the header files from DNA Calc: for Linux and the Mac as a shared library
  (give the file a name that ends in `.so`), for the browser as a `.wasm` file.
- **Excel-DNA** add-ins in C# are built again for Linux with the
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

A **COM add-in** made with .NET can be tried with it too: choose its `.dll` in the folder where it is installed. This is new. Our own C#
example works: a tab on the ribbon, a report written into cells, and events. Of the add-ins we took from others, most needed something
that isn't there yet, so expect yours to need it too. A task pane with Windows Forms controls does not show. Add-ins made with C++ or VB6 cannot run this way. Add-ins
made with Visual Studio's Office tools (VSTO) or with NetOffice run in DNA Calc on Windows only.

Windows compatibility gives an add-in no extra rights. Its [macro security](#macro-security-of-an-add-in) still decides what it may do. In the Windows app the setting does not exist, because everything there runs as it was built. In the browser it does
not exist yet.

## Load an add-in

1. Choose **File**, **Options**, **Add-ins…**.
2. Press **Browse…** and choose the add-in's file, or pick a COM add-in from the list and press **Load**.
3. When the add-in may do more than your default allows, or its file came from the internet or a network folder, DNA Calc says so and
   waits. Press **Load it** if you trust where it came from. DNA Calc remembers that for this add-in and loads it again the next
   time it starts.

In the browser, first open the **Macro security** window (press **Alt+Q** and type `macro security`) and choose **Guarded** as the
default. Every add-in there needs it. [Macros in DNA Calc](macros.md) says what the levels mean.

**Make your own…** opens the [Workshop](workshop.md), where you choose the editor you write add-ins in.

The same window lists the add-ins you have, turns them off, and says why one did not load. For a kind that does not load where you are, it
gives the reason.

## Macro security of an add-in

In the Windows and Linux apps each add-in has a level of its own, as each workbook has: the [three levels](macros.md) are Off, Guarded and
Unguarded. While the add-in is not loaded, you choose it in the Add-ins window, under **Macro security**.

| Kind | Levels | What happens until you choose |
|---|---|---|
| VBA add-in | Off, Guarded, Unguarded | It loads and runs guarded, or Unguarded when that is your default |
| Office Add-in | Off, Guarded | It loads and runs guarded |
| XLL and COM add-in | Off, Unguarded | DNA Calc asks you, unless Unguarded is your default |

XLL and COM add-ins have no Guarded level. They are programs that run with all your rights, and DNA Calc cannot hold them back.

The list shows the level of each add-in. **Default (Off)** means that you have not chosen for this add-in and that your default is Off. A level
on its own, such as **Unguarded**, is your choice for this add-in, and the default does not apply to it. Below the list the window says what
that means for the add-in you selected. **Change the default…** opens [Macro security](macros.md), where the default for all workbooks and
add-ins is.

DNA Calc keeps your choice on your computer and never takes it from the add-in's
file. When the file of an add-in changes, for example because you installed a new version, DNA Calc asks you again before it loads it. It looks
at the add-in's own file and not at others beside it, except for an Office Add-in, where it looks at all of them. A COM add-in it knows by
its registered name.

In the Windows app a macro or another program can load an XLL with `Application.RegisterXLL`. The add-in's own macro security decides
this too. If DNA Calc would have to ask you, the add-in does not load and the answer is False; the Add-ins window then shows it, and you can
load it there. DNA Calc does not load it again at the next start. A Guarded macro can never load an XLL.

Started with `--macros`, the app uses that level for all add-ins of the run. An add-in named with `--addin` or `--xll` needs no other
permission.

## Help for your own functions

While you type a formula, DNA Calc shows a card with the function's arguments and what they are for. For a function of an add-in or of VBA code it uses what the
author wrote:

- **Excel-DNA, xlOil, C and C++.** The descriptions that the add-in registers, for example with `ExcelFunction` and `ExcelArgument`.
- **VBA.** The names of the arguments come from the code. For descriptions, add a worksheet named `_IntelliSense_`, which you can hide. Write
  `FunctionInfo` in A1 and `1` in B1. Each row from row 2 has the function's name, its description, a web address for more help, and then
  a name and a description for each argument.
- **Any of them.** A file beside the workbook or add-in, with the same name and the ending `.IntelliSense.xml`. In the browser DNA Calc cannot see such a file.

The worksheet and the file are those of Excel-DNA's IntelliSense add-in, so what you wrote for it works here. You don't need that add-in in
DNA Calc. If an add-in brings it along, DNA Calc keeps it from drawing a second card.

## What does not work yet

- Of an Office Add-in the functions, task panes and ribbon buttons work. Its dialogs and signing in do not work. In the Windows app Office Add-ins are new and tried little.
- An XLL add-in that was built again for Linux or the browser has its own buttons on the ribbon, except pictures and parts that need
  Windows. Its commands are in the Add-ins window too. The first Omarchy release, 0.1.0, has only the functions of such an add-in.
- Ribbon buttons of a VBA add-in do not appear. Its functions work.

If you write add-ins, the [developer pages](https://dnacalc.com/developers/addins/) have the tests and what they cover.
