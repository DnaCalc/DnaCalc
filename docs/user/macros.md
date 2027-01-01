# Macros in DNA Calc

An Excel workbook can carry macros: small programs written in VBA. DNA Calc runs them itself, without Excel. Because a macro is a
program that somebody else may have written, DNA Calc does not run it until you say so.

## Macro security has three levels

Excel asks one question about a workbook with macros: enable them or not. DNA Calc has a choice in between. The setting is called
**macro security**. Each workbook and each add-in has a level of its own, which you choose. It is one of these three:

| Level | What it means |
|---|---|
| **Off** | No macros run. |
| **Guarded** | Macros can read and change the workbook, but cannot reach your files, your settings, other programs or the network. |
| **Unguarded** | Macros can do anything you can do on this computer, as when you enable macros in Excel. |

Guarded is the level to try first. Most macros only work on the workbook, and those run at Guarded as they do in Excel. A macro that
needs more stops with an error, and DNA Calc says what it asked for.

Choose Unguarded only for a file you trust as much as a program you install.

What you have not decided about has the **default** level. The default is Off until you change it, so a new file waits for you.

## Choose the level of a workbook

A workbook whose macros are off, because you have not decided about it, shows one line above the cells.
**Run Guarded** starts its macros at Guarded, and the line goes away. The workbook's worksheet functions written in VBA start with them.
The **×** closes the line and leaves the macros off. A press on a button that has a macro then asks whether to run them at Guarded.

**More choices…** opens the **Macro security** window, which has all three levels and says what each one means. You find the same window
later in four ways:

- The status bar at the bottom says the level of a workbook with macros, such as **Macros: Guarded**. Press it.
- Press **Alt+Q** and type `macro security`.
- On the **Developer** tab press **Macro Security**. The desktop app shows this tab. In a browser, right-click the ribbon, choose
  **Customize the Ribbon…** and tick it.
- With **Retro** on (menus and toolbars in place of the ribbon) choose **Tools**, **Macro**, **Security…**.

The Windows and Linux apps remember your choice for that file on your computer. The next time you open the file, it has that level. **Use the
default** forgets the choice. A file cannot choose or raise its own level.

**When the file changes.** You chose the level for the file as it was. When you save the workbook in DNA Calc, your choice stays. When
another program changes the file, such as Excel or a colleague's computer, DNA Calc forgets a level above the default, says so above the
cells, and waits for you to choose again.

**Files from the internet and from a network folder.** Windows marks a file that you downloaded or received by mail. The default never
starts the macros of such a file, or of a file in a network folder (`\\server\folder`), even when the default is Unguarded. The line above
the cells says where the file came from, and you can still choose a level for that one file. Linux does not mark downloaded files, so there DNA Calc cannot tell them from your own.

## Change the default

1. Open the **Macro security** window: press **Alt+Q**, type `macro security` and press Enter.
2. Under **Default for other workbooks and add-ins**, choose **Off**, **Guarded** or **Unguarded**, and press **OK**.

The default holds for every workbook and every add-in you have not decided about. The apps remember it.

You can make Unguarded the default. The window shows this warning as soon as you choose it, and again whenever you open the window while
it is the default:

> With this default, every workbook and add-in you have not decided about can do anything you can do on this computer, as soon as you
> open it. Do this only if you trust everyone whose files you open. Files that Windows marks as coming from the internet, and files in
> a network folder, still wait for you.

An add-in counts as opened when you load it. DNA Calc does not load an add-in by itself that you have not added.

## Run one macro

Press **Alt+F8**, or choose **View**, then **Macros** on the ribbon. Choose a macro in the list, or type its name, and press **Review**. DNA Calc shows the code and what it may reach, and
runs it when you press **Run once**. This needs Guarded or Unguarded.

### In the browser

A web page cannot tell where a file came from. So the macros of a workbook that you open there wait, and nothing of them runs until you say so.
The line above the cells says that they are off. **Run Guarded** starts all macros of this workbook with one press: its buttons work
from then on, and macros that run by themselves, such as when the workbook opens or a cell changes, run too. When you press a button
that has a macro before that, DNA Calc asks the same question, and then runs the button's macro.

In the browser a workbook is Off or Guarded; Unguarded is not offered. The status bar says which, and **Macro security** changes it.
The choice is for this one workbook and is forgotten when you close it or leave the page: the next time, it asks again. A macro
gets a file only when you choose that file for it, and a file it writes is downloaded.

To read a macro before anything runs, choose **View**, **Macros**, and type its name. If you choose **Guarded** in that panel, you
can run that one macro without starting the others.

### From a command line

This sets one level for everything in that run, whatever you chose for a file or an add-in. It does not change what is remembered:

```sh
dna-calc --macros guarded --open book.xlsm
dnacalc run book.xlsm --macro Module1.Report --macro-level guarded
```

`dna-calc` is the app with a window, on Linux. `dnacalc` is the program for scripts.

## Edit macros in a code editor

DNA Calc has no code editor of its own, where Excel has its Visual Basic window. **Alt+F11**, or **Visual Basic** on the **Developer** tab, opens the macros of the workbook in the editor
you like, and your edits come back into the workbook while it is open. This works in DNA Calc on your computer, not in a browser page.

The first time, DNA Calc opens the [Workshop](workshop.md), a page where you choose the editor. From then on Alt+F11 goes straight there. On
Windows, DNA Calc IDE opens without a question where it was installed with DNA Calc. It needs Microsoft's .NET,
which DNA Calc doesn't install: if your computer has none that fits, the IDE asks before it installs it, and you can choose another editor there
instead. To change the editor later, press **Alt+Shift+F11**, or **Workshop** on the **Developer** tab.

The folder has a project file (`.basproj`) and a file for each module.

- **Your edits come into the workbook when you save a file in the editor.** With an editor connected to CalcVBA they come as you type.
  [VBA in the editor of your choice](https://github.com/DnaCalc/CalcVBA/blob/master/docs/reference/EDITORS.md) says how to connect one, VS
  Code and Neovim among them. You then also see errors and get completion. The program `calcvba-service` must be in the folder `CalcVBA` below
  DNA Calc's, where the installer puts it together with DNA Calc IDE, or the environment variable `CALCVBA_SERVICE` must name it.
- **The workbook's file changes when you save the workbook**, not before. The folder goes away when you close the workbook. Files you put
  there yourself go with it.
- **Editing does not turn macros on.** If the workbook's macros run already, the edited ones take their place, and their variables start
  empty again, as after a reset in Excel's VBA editor. If they are off, they stay off.
- **To add, rename or remove a module**, change its file and the project file, and save the project file last.
- A project locked with a password for viewing is not written out. A workbook without macros has nothing to open yet.

**Debugging** is off until you ask for it, because macros run slower with it. Search for the command **Let the code editor debug macros, or
stop that**. DNA Calc then says the number of its process; attach your editor's debugger to that number. The debugger is the
program `calcvba-cli`: take the one that belongs to your version of DNA Calc, because another may not find it. While a macro is stopped, DNA Calc
says so above the sheet, and the workbook waits until you go on or end the macro in the editor. The same command turns debugging off.
Set breakpoints in the module files (`.bas`) of the folder. For the code of a worksheet, a form or a class, set them in the module that the
debugger itself lists under the workbook's project, because the file has extra lines above the code. When an edit of yours comes into the
workbook, debugging starts again: attach your editor again.

You can ask for both when you start the app: `dna-calc --edit-macros --debug-vba --open book.xlsm`. It then prints the folder and opens no
editor. `--editor` with the full path of a program makes Alt+F11 open that one in this run, and changes nothing you chose.

## Macros that change macros

Some tools are macros that read or write other macros: they add a module, copy code from one workbook to another, or export
every module to a folder. They use `ThisWorkbook.VBProject`. As in Excel, this is off until you allow it. A macro that tries gets
error 1004, "Programmatic access to Visual Basic Project is not trusted".

To allow it, open **Macro security** and turn on **Let Unguarded macros and add-ins read and change macro code**. The choice holds
for every workbook until you turn it off. From a command line, add `--macro-code-access` for one run:

```
dnacalc run book.xlsm --macro Module1.ExportAll --macro-level unguarded --macro-code-access
```

A Guarded macro never reaches macro code, whatever you choose here. Turn this on only for macros you trust: a macro that
writes macros can put code into any workbook you have open.

## What a macro can do at Guarded

| A macro tries to | Guarded |
|---|---|
| Read and change the workbook | Yes |
| Show a message or ask you for input | Yes |
| Ask you to choose a file | Yes |
| Use the clipboard | Yes |
| Print | Yes |
| Read files on your computer | No |
| Write, rename or delete files | No |
| Start another program | No |
| Read the computer's environment variables | No |
| Read or write saved program settings | No |
| Call a library outside DNA Calc (VBA's `Declare`) | No |
| Use another program's objects, such as Word's (`CreateObject`) | No |
| Press keys for you (`SendKeys`) | No |
| Reach the network or open a web address | No |
| Change VBA code | No |

A Guarded macro can also change another workbook that is open, for example one at Unguarded, whose formulas may read files and
the network. From then on that workbook's formulas reach only what they reached before. When one asks for something new, a line
above the cells says **Some formulas are held back** and names what they ask for. Press **Allow** if you trust what the macro wrote.
Changing only how cells look holds nothing back. The workbook remembers this when you save it and open it again in DNA Calc.
A Guarded macro cannot start an Unguarded workbook's macro later by a time or a key either (`Application.OnTime`, `OnKey`).

At Unguarded all of these are allowed, changing VBA code only after you [allow that too](#macros-that-change-macros). Some still need Windows: on Linux and in the browser there is no Word to start.

## Macros that press keys

At Unguarded a macro can press keys for you with `SendKeys`, as `Application.SendKeys "{F5}C7~"` does. In Excel such keys go to the
window in front, whichever program it belongs to. DNA Calc presses them only in its own window: in the cells, in its dialogs, and in the
questions and forms that macros show. It presses none in **Macro security** or the **Add-ins** window, so no macro can allow itself more.

The keys are pressed when the macro ends, or when it asks you something: keys sent just before a `MsgBox` answer it. A run without a
window, such as `dnacalc run`, gives an error.

## Windows compatibility

This is a choice of DNA Calc on Linux. Most macros were written for Windows: they look for files on `C:` and may call functions that are
part of Windows. A computer with Linux has neither. **Windows compatibility** is a setting for such a macro. It is off until you turn it on.

| | Off (the portable way) | On |
|---|---|---|
| The path of a file | The computer's own: `/home/ann/Documents/book.xlsm` | A Windows path: `C:\Users\ann\Documents\book.xlsm` |
| `Application.PathSeparator` | `/` | `\` |
| Files outside your home folder | Their own path, such as `/data/prices.csv` | On drive Z: `Z:\data\prices.csv` |
| `Declare` of a function of Windows, such as `GetTickCount` in `kernel32` | An error that says so | About 60 common functions have a stand-in in DNA Calc. The others give an error |
| `Declare` of a library made for Linux, beside the workbook or loaded by an add-in | Works at Unguarded | Works at Unguarded |
| `CreateObject("Scripting.FileSystemObject")`, `"Scripting.Dictionary"`, `"VBScript.RegExp"` | Works at Unguarded | Works at Unguarded |
| `CreateObject("WScript.Shell")` | An error | Reads variables and folders, but starts no programs |

`C:` is a folder of DNA Calc's own, except for your home folder and the Documents and Desktop folders in it.

**Which to choose.** Turn it on when you have a macro made for Windows and want to see whether it runs. Leave it off for macros you write
for Linux: they then meet nothing but the computer's own files and libraries, and that stays the same from version to version. What
Windows compatibility covers will grow and change.

**It gives a macro no rights.** At Guarded a macro reaches no files either way.

- **In the app** open the workbook with macros and then the **Macro security** window, which has a check box, **Windows compatibility**. DNA Calc
  remembers it for that file on your computer, and starts the workbook's macros again. A file cannot turn it on itself. For every workbook of one run, start
  the app with `dna-calc --windows-compatibility`.
- **From a command line**, add `--windows-compatibility`:

```sh
dnacalc run book.xlsm --macro Module1.Report --macro-level unguarded --windows-compatibility
```

To decide yourself which folder a drive stands for, give `dnacalc` a file with `--mounts`. This turns Windows paths on, and at Guarded a macro
may then use the folders in that file, but no others:

```toml
[[mount]]
windows = 'D:\Models'
host = '/data/models'
mode = 'read'
```

## Macros and add-ins

An add-in has a level of its own, which you choose in the Add-ins window. See [Add-ins in DNA Calc](add-ins.md).

The levels of a workbook and an add-in stay apart. The functions of an add-in you made Unguarded also work in a workbook that is Guarded
or Off, and they then do what the add-in may do, not only what the workbook may.
