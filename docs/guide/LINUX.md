# DNA Calc on Linux

From installing it to a working add-in, for people and for the agents that work for them. Every command here was run on
Ubuntu 24.04. What does not work is said where you would look for it, and again [at the end](#what-works-and-what-does-not).

There are two programs. Install either or both.

| | Program | Use it to |
|---|---|---|
| The app | `dna-calc` | work in a workbook in a window, run its macros and forms, load add-ins |
| The command line | `dnacalc` | calculate, compare, read, edit and print workbooks from a script, run macros, or show the workbook in your own browser |

Both are for 64-bit Intel and AMD processors. There is no build for ARM yet.

## 1. Install

Download the files from [version 0.3.0](https://github.com/DnaCalc/DnaCalc/releases/tag/linux-v0.3.0), a preview.

The app needs Ubuntu 24.04 or later, or Debian 13:

```sh
sudo apt install ./dna-calc_0.3.0_amd64.deb
dna-calc                     # or choose DNA Calc among your applications
```

On another distribution, install WebKitGTK 4.1 (`webkit2gtk-4.1` on Fedora and Arch), then unpack
`dna-calc-0.3.0-linux-x64.tar.gz` anywhere and run its `bin/dna-calc`. On Arch and Omarchy there is
[a package of its own](../../deploy/linux/omarchy/README.md).

The command line needs nothing but the system's own C library (glibc 2.31, from 2020, or later): install
`dnacalc_0.3.0_amd64.deb`, or unpack `dnacalc-0.3.0-linux-x64.tar.gz` and put `dnacalc` on your `PATH`.

Both keep their settings in `~/.config/dnacalc`. The app keeps the page's own data in `~/.local/share/dnacalc/webview`.
A workbook reaches the network only by its own formulas, such as WEBSERVICE, and by the add-ins and macros you allow.

The app looks for a newer version of itself a few seconds after it starts and every three hours. The request says nothing about you,
your computer or your workbooks, and nothing is installed without your click. Where you unpacked the `.tar.gz` in a folder of your own,
the app can then update itself. Where it was installed from the `.deb`, its button **New version** leads to the download page.
**File**, **Options**, **Updates…** switches this off, and so does `DNACALC_UPDATES=off` in the environment. `dnacalc`, the command
line, never looks.

To build them from this repository: [deploy/linux/package-desktop.sh](../../deploy/linux/package-desktop.sh) and
[deploy/linux/package.sh](../../deploy/linux/package.sh) say what they need in their first lines.

## 2. Open a workbook

```sh
dna-calc book.xlsx
dna-calc book.xlsm --macros guarded
dna-calc --help
```

From a script, without a window:

```sh
dnacalc get    book.xlsx Sheet1!A1 B2                  # formula, stored value and calculated value
dnacalc set    book.xlsx A1 "=1+2" --out new.xlsx      # type into cells, calculate, save
dnacalc recalc book.xlsx --out new.xlsx
dnacalc diff   book.xlsx                               # our values against those Excel stored in the file
dnacalc text   book.xlsx                               # what the file holds, as lines of text: for git diff
dnacalc tui    book.xlsx                               # the worksheet in this terminal
dnacalc print  book.xlsx --out book.pdf
dnacalc serve                                          # the workbook in your own browser, on this computer only
```

When you type these at a prompt yourself, put an address that names a sheet in single quotes, `'Sheet1!A1'`: otherwise the shell takes the
exclamation mark for a command of its own and answers "event not found". In a script it does no harm.

`--json` prints one JSON document; `serve` and `tui`, which stay open, do not take it. The exit code is 0 when all is done, 1 when cells differ or are refused, and 2 for a wrong
command line or a refusal. A formula that DNA Calc cannot calculate is refused with a reason, never guessed.
`NOW` and `TODAY` give this computer's local time. A saved workbook keeps its own calculation mode, manual or automatic.

A workbook that calculates in circles on purpose (**Enable iterative calculation**) goes on with each calculation, as in Excel. Every entry of
`set` is one, and so are opening the file to read it and `recalc`. So a running total can be steps further in `get` than in the saved file;
`dnacalc text` shows what is saved.

`get`, `set`, `recalc`, `diff` and `print` read and show numbers and dates as in US English, so that a script gives the same result on
every computer. The app and `dnacalc tui` follow your region. If that is not US English, give the commands your region too, for example
`--locale de-DE`: otherwise `1,5` typed in the terminal and `1,5` given to `set` are different numbers. Formulas are written
in English with commas either way.

### Copying between terminals

Inside one workbook, `dnacalc tui` copies cells whole, with formulas, formats and full precision. To another program, or to a second
terminal, it sends **the text that the cells show**, and what comes in with the terminal's own paste is read as if you had typed it. Excel
does the same with plain text. So check these before you copy numbers that way:

- A sign, a century or an hour that the format does not show is lost: a loss shown only in red, `31-Jan-30`, `30:00.0` for 8:30.
- Dates that show the day first come back wrong in a region that types the year first, and `22.45` for a time can be read as a number.
  Give the cells `yyyy-mm-dd` or `hh:mm:ss` with colons first.
- Text in the clipboard that is the same as what you last copied is taken to be those cells, formulas included. Press Esc first, which
  ends the copying, when the text comes from another program.

## 3. Macros and forms

DNA Calc runs the VBA macros of a workbook itself, without Excel. A macro is a program that somebody else may have written, so
none runs until you choose how much it may do. That setting is **macro security**. Each workbook and each add-in has its own. Excel has no such three levels:

| Level | What macros may do |
|---|---|
| **Off** | Nothing. DNA Calc starts here |
| **Guarded** | Read and change the workbook, show forms and messages. They don't reach your files, other programs, settings or the network |
| **Unguarded** | All that you may do on this computer, as macros in Excel |

Start with Guarded: most macros need no more. In the app a line above the cells offers **Run Guarded**, and the app remembers your choice for that
file. The **Macro security** window (Alt+Q, type `macro security`) has all levels, and the default for workbooks and add-ins you have not decided about. For one run only, name a level on the command line, as `--macros guarded` above:
it then holds for everything in that run. Linux does not mark files from the internet, so the app cannot tell them from your own.
[Macros in DNA Calc](../user/macros.md) says in full what each level allows.

A UserForm opens over the sheet, drawn by DNA Calc's own library, CalcForms. The same library draws the program's dialogs.

```sh
dnacalc run book.xlsm --macro Module1.Total --arg 4 --macro-level guarded --out new.xlsm
dnacalc run book.xlsm --all --macro-level guarded      # every macro that needs no question answered, each on its own copy
dnacalc portability book.xlsm                          # what in its VBA depends on Windows
```

VBA that needs Windows itself does not run: `CreateObject` of a program such as Word, and ActiveX controls other than the usual ones
of a form.

A macro on Linux finds files under their own paths, such as `/home/ann/book.xlsm`. Many macros were written for Windows and expect
`C:\` or call a function of Windows. For those, turn on **Windows compatibility**: a check box in the **Macro security** window, or
`--windows-compatibility` on the command line. DNA Calc then shows the macro Windows paths and stands in for about 60 functions of Windows.
It gives the macro no extra rights. [Windows compatibility](../user/macros.md#windows-compatibility) says what differs, and when to leave it off.

## 4. Add-ins

An add-in brings a workbook more functions, buttons and panels. Whether yours loads depends on how it was made:

| Your add-in | On Linux | Macro security |
|---|---|---|
| VBA add-in: `.xlam`, `.xla` | loads as it is | Guarded, or Unguarded if you choose it for this add-in |
| Office Add-in, in JavaScript: a `.zip`, or `manifest.xml` beside its files | loads as it is | Guarded |
| `.xll` made for Windows in C# with Excel-DNA | can be tried as it is with [Windows compatibility](../user/add-ins.md#windows-compatibility) and .NET 10. Built again for Linux, it needs neither: [LINUX_ADDINS.md](../architecture/LINUX_ADDINS.md) | Unguarded, as below |
| `.xll` made for Windows in C or C++, or Python with xlOil | does not load. Build it again for Linux from its source, and it does: [LINUX_ADDINS.md](../architecture/LINUX_ADDINS.md) | Unguarded: it is a program with all your rights, so the app asks you before it loads it |
| COM add-in | one made with .NET can be tried with [Windows compatibility](../user/add-ins.md#windows-compatibility). The others need Windows | Unguarded |

[Add-ins in DNA Calc](../user/add-ins.md) helps you find out which kind you have. `dnacalc` takes the same files with `--addin`.
Keep the name of an add-in made with Excel-DNA as it was built, capitals included: it finds its own parts by that name. Two versions go in
two folders.

In the app: press Alt+Q, type `add-ins`, press Enter, then **Browse...**. An add-in stays on the list and loads again at the next start.
For one run, or from a script: `dna-calc --addin Tools.xlam --macros guarded`.

### Your first add-in, in JavaScript

An Office Add-in needs no compiler. Make a folder with these five files; they are also in [linux/first-addin](linux/first-addin), and the app's package puts them in
`/usr/share/dna-calc/first-addin`.

| File | What it holds |
|---|---|
| [`manifest.xml`](linux/first-addin/manifest.xml) | the add-in's name, the namespace `FIRST`, its button on the ribbon and the names of the other files |
| [`functions.json`](linux/first-addin/functions.json) | each function's name, parameters and options |
| [`functions.js`](linux/first-addin/functions.js) | the functions |
| [`pane.html`](linux/first-addin/pane.html) | the task pane: a page that uses `Excel.run` |
| [`icon.png`](linux/first-addin/icon.png) | the button's picture |

The names in the manifest are relative to its folder, so no web server is needed. A manifest made for Excel, whose names are
`https://localhost:3000/...`, loads too: each address is looked up by its path beside the manifest.

```sh
dna-calc --addin docs/guide/linux/first-addin/manifest.xml --macros guarded
```

Type `=FIRST.GROSS(100)` and it shows 115. Type `=FIRST.CLOCK()` and it counts the seconds. Press **Prices** at the
end of the Home tab and the pane opens beside the sheet; choose an empty cell and press **Fill**. Edit a file, then start again to see the change.

To give it to somebody, put the five files in one archive (`zip first-addin.zip manifest.xml functions.json functions.js pane.html icon.png`).
They choose the archive in the Add-ins window. The same files load in Excel by the usual way for Office Add-ins, from a web server.

A function may return a value, an array, a Promise, or stream values. What `Excel.run` offers is listed member by member in
[OFFICE_JS_MAP.md](../architecture/OFFICE_JS_MAP.md). A member that is not there fails when it is used.

### An add-in in C, C#, or Python

An add-in that Excel loads as an `.xll` is a Windows program. Built again for Linux, from the same source, it loads here:
C and C++ with the Excel C API, C# with Excel-DNA, and Python with xlOil. How to build each, with examples and what each can do:
[LINUX_ADDINS.md](../architecture/LINUX_ADDINS.md).

## 5. DNA Calc inside your own program

For C, C#, Python, JavaScript and PowerShell there are libraries that calculate a workbook without a window:
[docs/guide/libraries](libraries/README.md).

## 6. An agent of your own

An agent program such as Claude Code can come into the workbook you have open. It reads the workbook, talks with you and
proposes changes, which you accept or dismiss: [your-own-agent.md](../user/your-own-agent.md).

An agent that works without you uses the command line of section 2 instead, with `--json`. Two habits help it: run `dnacalc diff`
first, which shows whether DNA Calc agrees with the values Excel stored, and write with `--out` to a new file.

## 7. When something goes wrong

| You see | Do |
|---|---|
| `error while loading shared libraries: libwebkit2gtk-4.1.so.0` | install WebKitGTK 4.1, see section 1 |
| `#NAME?` in a cell that calls a macro or an add-in | macros are off at the start: press **Run Guarded** in the line above the cells. Then look in the Add-ins window, which says why an add-in did not load |
| An empty or black window | start it as `WEBKIT_DISABLE_DMABUF_RENDERER=1 dna-calc`: some graphics drivers need it |
| A formula is refused | `dnacalc get book.xlsx Sheet1!A1 --json` gives the reason |

A program that stops leaves its reason on the terminal it was started from. Send that and, if you may, the workbook to
<https://github.com/DnaCalc/DnaCalc/issues>.

## What works and what does not

As of 27 December 2026. "Works" means tried in the window or from the command line on Ubuntu 24.04, not only compiled.
It describes version 0.3.0.

| | State |
|---|---|
| Open, edit, calculate and save `.xlsx`, `.xlsm`, `.xlsb` | works |
| The same calculation as on Windows, to the last bit | works: the same engine and tests |
| VBA macros and workbook events | work, apart from the parts of Excel's object model that are missing. Of 168 workbooks with macros taken from public web sites, version 0.3.0 loads the macros of 167, and in 158 the macros that start by themselves ran without a fault (`dnacalc run BOOK --open --macro-level guarded`). |
| UserForms and controls on sheets | work, drawn by CalcForms |
| VBA add-ins (`.xlam`) | their functions work. Their ribbon buttons do not appear |
| Office Add-ins | functions (also streaming ones and ones that answer later), task panes and ribbon buttons work. The buttons stand on the tab, group and menu that the manifest names, with its pictures. Dialogs (`displayDialogAsync`) and signing in do not work |
| Add-ins in C, C#, Python built for Linux | functions, commands, ribbon buttons, panes (not in Python) and events work, such as those of opening, saving, closing and printing a workbook. In full: [LINUX_ADDINS.md](../architecture/LINUX_ADDINS.md) |
| Windows `.xll` files made with C or C++, COM add-ins not made with .NET, `CreateObject` of Windows programs | do not work |
| References of VBA to another project, such as Solver | the other macros of the workbook run. One that calls Solver stops with an error |
| Your own agent in the open workbook | works |
| Wayland | runs under XWayland or natively, as GTK chooses. Tried on X11, and on the Sway compositor for Omarchy |
| ARM processors, Flatpak, AppImage, a package repository with updates | not there yet |

Missing members of Excel's object model stop the macro with an error that names the member. That name is what to report.
