# Macros in DNA Calc

An Excel workbook can carry macros: small programs written in VBA. DNA Calc runs them itself, without Excel. Because a macro is a
program that somebody else may have written, DNA Calc does not run it until you say so.

## Macro security has three levels

Excel asks one question about a workbook with macros: enable them or not. DNA Calc has a choice in between. The setting is called
**macro security**, and it is always at one of three levels:

| Level | What it means |
|---|---|
| **Off** | No macro runs until you enable the macros of a file. DNA Calc starts at this level. |
| **Guarded** | Macros can read and change the workbook, but cannot reach your files, your settings, other programs or the network. |
| **Unguarded** | Macros can do anything you can do on this computer, as when you enable macros in Excel. |

Guarded is the level to try first. Most macros only work on the workbook, and those run at Guarded as they do in Excel. A macro that
needs more stops with an error, and DNA Calc says what it asked for.

Choose Unguarded only when you trust everyone whose workbooks you open, because the level is not for one workbook. At Guarded and at
Unguarded, the macros of every workbook you open may run as it opens.

## Choose the level

1. On the ribbon choose **View**, then **Macros**.
2. Press **Off**, **Guarded** or **Unguarded** at the top of the panel. The sentence under the buttons says what the level means.
3. In the Windows and Linux apps, open the workbook again. Its macros, and its worksheet functions written in VBA, then run at the new level.

You can also run one macro without opening the workbook again. Type its name in the same panel, such as `Module1.Report`, and press
**Review**. DNA Calc shows the code and what it may reach, and runs it when you press **Run once**.

The Windows and Linux apps remember the level. The browser does not: each visit starts at Off, and Unguarded is not offered there.

### Only this file

In the Windows and Linux apps, a workbook with macros shows a bar above the cells while the level is Off. **Enable macros for this
file** runs the macros of that one file and leaves the level at Off. They then run as at Unguarded, so do this only for a file you
trust. The button is missing for a file that came from the internet or from a network folder.

### In the browser

A web page cannot tell where a file came from. So a workbook's macros never start by themselves there. At Guarded you can review and
run them one at a time. A macro gets a file only when you choose that file for it, and a file it writes is downloaded.

### From a command line

This sets the level for one run and does not change what is remembered:

```sh
dna-calc --macros guarded --open book.xlsm
dnacalc run book.xlsm --macro Module1.Report --macro-level guarded
```

`dna-calc` is the app with a window, on Linux. `dnacalc` is the program for scripts.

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

At Unguarded all of these are allowed. Some still need Windows: on Linux and in the browser there is no Word to start.

## Windows compatibility

This is a choice of DNA Calc on Linux. Most macros were written for Windows: they look for files on `C:` and may call functions that are
part of Windows. A computer with Linux has neither. **Windows compatibility** is a setting for such a macro. It is off until you turn it on.

| | Off (the portable way) | On |
|---|---|---|
| The path of a file | The computer's own: `/home/ann/Documents/book.xlsm` | A Windows path: `C:\Users\ann\Documents\book.xlsm` |
| `Application.PathSeparator` | `/` | `\` |
| Files outside your home folder | Their own path, such as `/data/prices.csv` | On drive Z: `Z:\data\prices.csv` |
| `Declare` of a function of Windows, such as `GetTickCount` in `kernel32` | An error that says so | About 60 common functions have a stand-in in DNA Calc. The others give an error |
| `Declare` of a library made for Linux | Works at Unguarded | Works at Unguarded |
| `CreateObject("Scripting.FileSystemObject")`, `"Scripting.Dictionary"`, `"VBScript.RegExp"` | Works at Unguarded | Works at Unguarded |
| `CreateObject("WScript.Shell")` | An error | Reads variables and folders, but starts no programs |

`C:` is a folder of DNA Calc's own, except for your home folder and the Documents and Desktop folders in it.

**Which to choose.** Turn it on when you have a macro made for Windows and want to see whether it runs. Leave it off for macros you write
for Linux: they then meet nothing but the computer's own files and libraries, and that stays the same from version to version. What
Windows compatibility covers will grow and change.

**It gives a macro no rights.** At Guarded a macro reaches no files either way.

- **In the app** the bar above the cells of a workbook with macros has a check box, **Windows compatibility**. DNA Calc remembers it for that
  file on your computer, and starts the workbook's macros again. A file cannot turn it on itself. For every workbook of one run, start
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

Macro security also decides which add-ins may load. See [Add-ins in DNA Calc](add-ins.md).
