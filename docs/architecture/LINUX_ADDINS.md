# Add-ins for DNA Calc on Linux: C, C#, Python

For someone, or an agent, who has an add-in for Excel or wants to write one. An `.xll` made for Windows doesn't load on
Linux. The same source, built again, does: worksheet functions, functions that answer later, live data, commands, panes.
Nothing here needs Windows, Excel or Wine.
This is the portable way: what this page says works stays so. If you only want to try a Windows `.xll` made with Excel-DNA as it is, turn on
[Windows compatibility](../user/add-ins.md#windows-compatibility), in DNA Calc 0.3.0 or later. That is best effort, and it changes from version to version.

| You write in | You need | Example |
|---|---|---|
| C or C++, Excel's C API | a C compiler and our `xlcall.h` | [first.c](../guide/linux/addins/c/first.c) |
| C++ with [xlOil](https://github.com/cunnane/xlOil) | g++ 11 or later, and one folder | [FirstAddin.cpp](../../migration/xloil-linux/cpp/FirstAddin.cpp) |
| C#, Visual Basic, F# with [Excel-DNA](https://excel-dna.net) | the .NET SDK 10 and two packages | [csharp](../guide/linux/addins/csharp) |
| Python with [xlOil](https://github.com/cunnane/xlOil) | Python 3 with numpy, and one folder; no compiler | [Prices.py](../guide/linux/addins/python/Prices.py) |

An add-in in JavaScript, or one that must run in the web page too, is another way: [LINUX.md](../guide/LINUX.md#4-add-ins)
and [ADDIN_PANES.md](ADDIN_PANES.md).

State on 26 December 2026: 64-bit Intel and AMD only. The Linux versions of Excel-DNA and xlOil are ours, made from their public sources. They are
**experimental**: downloads on DNA Calc's own GitHub page, not releases of the two projects, and not in NuGet or PyPI.

## 1. Get the libraries

From the release [linux-addins-v0.1.0](https://github.com/DnaCalc/DnaCalc/releases/tag/linux-addins-v0.1.0), into one folder:

```sh
mkdir -p ~/linux-addins/packages && cd ~/linux-addins/packages
at=https://github.com/DnaCalc/DnaCalc/releases/download/linux-addins-v0.1.0
curl -fLO $at/ExcelDna.AddIn.Linux.0.1.0-linux.nupkg -O $at/DnaCalc.Excel.AddIn.0.1.0-linux.nupkg     # C#, Visual Basic, F#
curl -fLO $at/xloil-python-3.12-linux-x86_64.tar.gz                                                   # Python 3.12; also 3.11, 3.13
curl -fLO $at/linux-addin-samples-0.1.0.tar.gz                                                        # 28 add-ins ready to load
```

| | Needs |
|---|---|
| All of it | DNA Calc or `dnacalc` ([LINUX.md](../guide/LINUX.md)), glibc 2.34: Ubuntu 22.04, Debian 12, Fedora 36, or later |
| Excel-DNA | the .NET SDK 10 to build an add-in, the .NET runtime 10 to use one |
| xlOil | exactly the Python that is in the file's name, with numpy. `libpython3.12.so` must be found: on Ubuntu and Debian `sudo apt install python3-numpy libpython3.12` |
| Buttons on the ribbon, events of the workbook | DNA Calc 0.2.0. In 0.1.0 the functions and commands of the same add-in work |

`SHA256SUMS` beside the files checks the downloads. `DnaCalc.Excel.AddIn` is for add-ins. `DnaCalc.Excel`, among
[the libraries](../guide/libraries/README.md), is for programs of your own that open workbooks.

For another Python version, or to change the libraries, build them. In a clone of this repository, on Ubuntu 24.04 with Rust and
`sudo apt install g++-11 python3-dev python3-numpy`:

```sh
LINUX_ADDINS=~/linux-addins migration/linux-addins.sh build            # both; or: build exceldna, build xloil
```

It takes about five minutes, fetches exactly known commits, gets .NET into that folder when the computer has none, and fills
`~/linux-addins/packages` with the same files.

## 2. Build an add-in

### C or C++

```sh
cd docs/guide/linux/addins/c
cc -shared -fPIC -fshort-wchar -I../../../../../crates/calc-xll-abi/include \
   -o first.xll first.c ../../../../../crates/calc-xll-abi/include/xlcall.c
```

- `-fshort-wchar` is needed: Excel's characters have 16 bits. `L"..."` is then right, but the C library's `wcslen`, `wprintf` and their
  like are wrong, because they expect 32 bits. Use `xlcall_wcslen`, or loops of your own.
- Our `xlcall.h` has Microsoft's names and layouts, so most sources need no change.
- A source that includes `<windows.h>` compiles too, with `-I../../../../../crates/calc-xll-abi/include/linux` first. That `windows.h` has the
  types, texts, memory and clock that add-ins use, and they answer as on Windows. It has no windows, dialog boxes, registry or
  `MessageBox`, so the compiler shows you each place to change. `xlcAlert` shows a message on both systems.
- `DllMain` compiles and is never called. Do its work in `xlAutoOpen`.
- C sources need `-std=gnu17` with a compiler of 2025 or later: `XLOPER` has a member called `bool`, which is a word of C since C23.
- Microsoft's own `XLCALL.CPP` is replaced by our `xlcall.c`; a source that includes `<xlcall.cpp>` gets ours from the same folder.
- Two habits work only with Microsoft's compiler for Windows, and compile here without a word. A `va_list` is not an array of pointers, and the
  arguments of a function don't lie behind one another in memory (`&px1 + i`). Both crash or give wrong answers on Linux. Copy the arguments into
  an array first: `rgpx[i] = va_arg(list, LPXLOPER12)`, or `LPXLOPER12 rgpx[] = {px1, px2, px3}`.
- `Excel4` and `Excel4v` work, so an add-in written for Excel 2003 loads without `Excel12`, and its functions may have the old types `C`,
  `D`, `F`, `G`, `K`, `O`, `P` and `R`. An `XLOPER` holds what it holds in Excel: a text of more than 255 characters
  becomes `#N/A`, and a reference beyond `IV65536` `#REF!`. Its texts are in code page 1252, not in UTF-8. Not in the browser.
- Leave out `-fshort-wchar` and `XLOPER12` strings are wrong without a message from the compiler. That is the first thing to check when text looks broken.

**Excel's objects in C++.** Code that writes `sheet->Range[L"A1"]->NumberFormat = L"0.00"`, with the classes that Visual C++ makes by `#import`, keeps that
code. In place of the `#import` lines it includes our `excel_classes.h`: all of Excel's, Office's and the VBA editor's (`VBIDE`) classes and constants under the same names,
with `_variant_t`, `_bstr_t`, `SAFEARRAY`, the `...Ptr` types and `_com_error`. The example fills a table, sorts it, adds a chart of it and reads it back:
[objects.cpp](../guide/linux/addins/cpp/objects.cpp).

```sh
cargo xtask object-library --cpp excel-cpp        # in a clone of this repository; migration/linux-addins.sh packs the same as excel-cpp.tar.gz
abi=crates/calc-xll-abi/include
cc -fPIC -fshort-wchar -I$abi -c $abi/xlcall.c
clang++ -std=c++17 -shared -fPIC -fshort-wchar -fdeclspec -I$abi -Iexcel-cpp \
   -o objects.xll docs/guide/linux/addins/cpp/objects.cpp excel-cpp/excel_com.cpp xlcall.o
```

- Properties need clang with `-fdeclspec`, or Visual C++. With g++ write the functions behind them: `sheet->GetRange(L"A1")->PutNumberFormat(L"0.00")`.
- `DnaCalcApplication()` gives the `Application` of the running DNA Calc, in a command, an event or, to read, a worksheet function.
- A member that DNA Calc doesn't have compiles, and throws a `_com_error` that names it when it is called.
- An optional argument that you leave out is left out. Visual C++ passes the type library's default there. Give the ones that matter, on both systems.
- Methods that answer an object have their `raw_` form too, such as `raw_Item`, which gives an `HRESULT` and throws nothing.
- There are no events and no `CreateInstance`, and collections have `Count` and `Item`, without `_NewEnum`.

**VBA that calls your library.** Macros of a workbook can call functions that your add-in exports, as in Excel: `Declare PtrSafe Function Price Lib "pricing.dll" (...)`.
On Linux DNA Calc takes `pricing.so` or `libpricing.so` from the workbook's folder, or else the library of that name that an add-in has loaded, wherever it is.

- It needs macro security at Unguarded, a setting of DNA Calc ([macros.md](../user/macros.md)).
- A `Variant` is the `VARIANT` of `excel_com.h`, and texts and arrays in it are its `BSTR` and `SAFEARRAY`. Change or return them with its functions
  (`SysAllocStringLen`, `VariantClear`, `SafeArrayCreate`), because VBA frees them. A cell that a formula passes is an `IDispatch`: `Excel::RangePtr cells(value.pdispVal)`.
- The C API and `DnaCalcApplication()` answer while the library runs, as in a command. When a cell called the VBA function, they answer as in a worksheet
  function. `xlfCall` fails there.
- An add-in can write such VBA itself, through `Workbook.VBProject`, once the person allows changes of macro code. xlOil gives a workbook its own Python functions this way.

The samples of Microsoft's Excel 2013 SDK were built this way in December 2026. `EXAMPLE.C` needs no change. `FRAMEWRK.C`, with its handy `Excel12f` and
`TempStr12`, needs an array in place of its two `va_list` casts. `GENERIC.C` needs an array in `FuncSum`, and its native dialog box left out.
File names are the other thing: Linux tells `FRAMEWRK.H` from `framewrk.h`. Their functions and commands answer as in Excel 16.0.20729, compared there. The toolbar that `GENERIC.C`
describes never appears, in Excel either: its table is wrong, and `xlfAddToolbar` answers `#VALUE!`.

### Dialog boxes, toolbars and Esc in C

- `xlfDialogBox` shows the dialog box of a table in the desktop app, in a page of `dnacalc serve`, and in the browser. The
  items stand where Excel 16.0.20729 puts them, to the pixel at 100%: `crates/calc-host/src/c_api_dialog/excel_places.txt` has 153 boxes that Excel
  measured, among them the examples of [XlDialogBox](https://github.com/Excel-DNA/XlDialogBox). They work and answer as in Excel: buttons, texts, edit
  boxes for a text, a number, a formula or a reference, options, check boxes, group boxes, icons, lists, drop-down lists, lists with an edit box, and
  lists of files and folders, also with 100 added (the dialog ends there) or 200 (dimmed). A list has the name of an array that `xlfSetName` set, or
  an array constant such as `{"A","B"}`. A list whose last column has a name takes several choices and gives that name the numbers of the chosen rows.
- A click on cells, or a drag over them, writes their address in a box for a reference or a formula, as in Excel. While another window of DNA Calc
  stands under the dialog box, such as the Add-ins window, the cells can't be reached.
- A choice in the list of folders (item 19) moves the program's current folder, as add-ins expect. In a page those lists are empty: a page has no
  folders, and `dnacalc serve` doesn't show the files of the computer it runs on to whoever is at the page.
- Excel refuses picture buttons (item 23) in a table of the C API, and so does DNA Calc. `dnacalc run`, which has no window, refuses every dialog box.
- In the browser a dialog box needs a page that is isolated from other sites (`crossOriginIsolated`), because the add-in waits in its own worker.
- `xlfAddToolbar`, `xlcShowToolbar`, `xlfDeleteToolbar`, `xlfGetToolbar`, `xlfGetTool`, `xlfEnableTool` and `xlfPressTool` work on the add-in's own
  toolbars. A visible one is on the Add-ins tab, as in Excel, in the group Custom Toolbars. Its buttons have words there and not a picture: the balloon
  text, or the status text, or the macro's name. A button without a macro, one of Excel's own, is left out.
- `xlAbort` in a command says whether the person pressed Esc in the desktop app since the command began. It stays so until `xlAbort` with `FALSE`. The
  window answers during such a call only, so a long command should make one now and then. In a worksheet function it
  works on Windows, while a window of DNA Calc is in the foreground, and elsewhere it is always `FALSE`.

### C# with Excel-DNA

```sh
cd docs/guide/linux/addins/csharp
dotnet build -c Release -p:RestoreSources="$HOME/linux-addins/packages;https://api.nuget.org/v3/index.json"
ls bin/Release/net10.0/packed/FirstAddIn.xll       # one file with everything but .NET itself
```

- The project has `net10.0` as target, a reference to `ExcelDna.AddIn.Linux` and a file `<Project>-AddIn.dna`. On Windows
  Excel-DNA writes the `.dna` file itself; here you supply it.
- To keep one project for both systems, give it two targets and a condition on the references, as
  [HtmlPaneExample.csproj](../../crates/calc-form-pane/dotnet/HtmlPaneExample/HtmlPaneExample.csproj) does.
- `DnaCalc.Excel.AddIn` holds `Microsoft.Office.Interop.Excel` for DNA Calc. With it `(Application)ExcelDnaUtil.Application` works in
  commands and panes. A member that DNA Calc doesn't have isn't in it, so the compiler tells you, not the user.
- Native libraries of a NuGet package (SQLite, for one) must lie beside the add-in; [Data](../../crates/calc-form-pane/dotnet/Data) shows it.
- Who uses the add-in needs the .NET runtime 10, not the SDK.

### C++ with xlOil

xlOil's C++ library makes functions, commands, ribbons and events shorter to write than the C API does. The same source is an add-in for Excel when it is built with
xlOil on Windows.

```sh
# The folder for C++ is not among the downloads yet. Section 1 says how to build it.
mkdir ~/xloil-cpp && tar -xzf ~/linux-addins/packages/xloil-cpp-*.tar.gz -C ~/xloil-cpp --strip-components=1
~/xloil-cpp/xloil-c++ ~/xloil-cpp/FirstAddin.cpp -o ~/my-addin/FirstAddin.xll
```

- `xloil-c++` is a script that calls g++ (11 or later) with what xlOil needs. Give it as many files and options as you like.
- The add-in needs the folder `lib`. It looks beside itself first, so copy `lib` there when you give the add-in away.
- `thisApp().com().Range[L"A1"]->NumberFormat = L"0.00"` compiles as on Windows with clang: `CXX=clang++ ~/xloil-cpp/xloil-c++ ...`, and
  `#include <xlOil/ExcelTypeLib.h>`. With g++ write `thisApp().com().GetRange(L"A1")->PutNumberFormat(L"0.00")`. What differs from Windows is under
  "Excel's objects in C++" above.
- An add-in that you have already: build it with `xloil-c++` and change what the compiler names. Files that use the Windows API need their own
  Linux part.

### Python with xlOil

```sh
mkdir ~/my-addin && tar -xzf ~/linux-addins/packages/xloil-python-*.tar.gz -C ~/my-addin --strip-components=1
cp docs/guide/linux/addins/python/Prices.py ~/my-addin/
cp ~/my-addin/xlOil.xll ~/my-addin/Prices.xll      # the .xll loads the .py with the same name
```

Nothing is compiled: write the Python file, copy `xlOil.xll` to its name. When you save the file while the app has the
add-in open, its functions are loaded again. `MyFunctions.py` and `LiveFunctions.py` in the folder show more.

## 3. Load it

In the app: **View**, **Macros**, **Unguarded** (an add-in is a program with all your rights), then Alt+Q, `add-ins`, Enter,
**Browse...**. Its commands are in the same window. For one run: `dna-calc --addin Prices.xll --macros unguarded`.

From a script, which is also the quickest test:

```sh
dnacalc set book.xlsx C1 '=WITH_TAX(100)' --addin ~/my-addin/Prices.xll --macro-level unguarded --out out.xlsx
dnacalc get out.xlsx C1                   --addin ~/my-addin/Prices.xll --macro-level unguarded --json
dnacalc run book.xlsx --macro PriceList   --addin ~/my-addin/Prices.xll --macro-level unguarded --out out.xlsx C2
```

`--addin` can be given more than once, and works with `run`, `recalc`, `diff`, `get`, `set`, `print` and `serve`. `--wait <seconds>` is how
long a calculation waits for functions that answer later (default 30). After a command it is how long the program takes the work that the command's own
tasks hand over (default 0). A streaming function gives its first value.

## 4. What works

| | C, C++ | Excel-DNA | xlOil Python |
|---|---|---|---|
| Functions with numbers, text, arrays, optional arguments, spilled results | yes | yes | yes |
| Functions that answer later | `xlAsyncReturn` | `ExcelAsyncUtil.Run`, `RunTask`, `ExcelAsyncHandle` | `async def` |
| Functions that keep changing | our `DnaCalcRtd*` exports ([rtd.rs](../../crates/calc-xll-host/src/rtd.rs)) | `Observe`, `ExcelRtdServer`, `XlCall.RTD`, Rx | `async def` with `yield`, `xlo.RtdServer` |
| [Help while a formula is typed](ADDIN_INTELLISENSE.md) | `xlfRegister`'s descriptions, or `<name>.IntelliSense.xml` beside the `.xll` | `ExcelFunction`, `ExcelArgument` | the docstring |
| The calling cell | `xlfCaller` | `XlCall.xlfCaller` | `xlo.Caller()` |
| Commands that change the workbook | `xlSet`, `xlc...`: [C_API_COMMANDS.md](C_API_COMMANDS.md); C++: `excel_classes.h` | the same, and `Application`, `Workbook`, `Range` ... | `xlo.app()`, `active_workbook()`, `Range` ... |
| Files through Excel's objects: `Workbooks.Open`, `SaveAs`, `Shapes.AddPicture2`, with Linux paths | `excel_classes.h`, `xlDnaObject` | `Application` ... | `xlo.app().to_com()` |
| A picture beside the cell that calculates | | | `xlo.insert_cell_image`; return a matplotlib figure or a PIL image after `import xloil.matplotlib` or `xloil.pillow` |
| Functions that only one workbook has | VBA in the workbook that calls the library, see above | | functions in a `.py` file beside the workbook, with the same name |
| Work handed over by another thread | | `ExcelAsyncUtil.QueueAsMacro` | `xlo.excel_callback` |
| [Events](#events) of the workbook and its sheets | | `Application`, `Workbook` and `Worksheet` events | `xlo.event` |
| Tabs and buttons on the ribbon | [`xlDnaRibbon`](#the-ribbon), `xlfAddMenu`, `xlfAddCommand` | `ExcelRibbon`, `MenuName`, `MenuText` | `xlo.ExcelGUI` |
| Panes beside the sheet | `xlDnaPane` | `CustomTaskPaneFactory` with a user control, also with WebView2 in it: [CUSTOM_TASK_PANES.md](CUSTOM_TASK_PANES.md); web page or CalcForms: [ADDIN_PANES.md](ADDIN_PANES.md) | no |
| `ExcelDna.Registration` | | yes | |
| One file to give away | yes | yes | no, a folder |

Events, panes and the ribbon need the app: `dnacalc` has no person who changes a cell.

### Events

An add-in hears of what a person, a macro or another add-in does in the workbook:

| | Excel-DNA | xlOil |
|---|---|---|
| Cells written, calculated, selected | `SheetChange`, `SheetCalculate`, `SheetSelectionChange`, `AfterCalculate` | the same names |
| A workbook opened, made new, shown or left | `WorkbookOpen`, `NewWorkbook`, `WorkbookActivate`, `WorkbookDeactivate` | the same names |
| Asked first, and can be stopped | `WorkbookBeforeSave`, `WorkbookBeforeClose`, `WorkbookBeforePrint`, `SheetBeforeDoubleClick`, `SheetBeforeRightClick` | the same names |
| Afterwards | `WorkbookAfterSave`, `WorkbookNewSheet`, `SheetActivate`, `SheetDeactivate`, `SheetFollowHyperlink`, `WindowActivate`, `WindowDeactivate` | the same names, without the two of windows |

`Workbook` and `Worksheet` have theirs in C#: `BeforeSave`, `NewSheet`, `Activate` and so on. Listen in a macro, which `ExcelAsyncUtil.QueueAsMacro` gives in
`AutoOpen`, because Excel's objects are not there yet while an add-in opens. Samples:
[SaveCheck.cs](../../crates/calc-form-pane/dotnet/SaveCheck/SaveCheck.cs) and
[SaveCheck.py](../../migration/xloil-linux/python/driver/SaveCheck.py) refuse to save a workbook that has no title.

- An event that asks first waits for the handler, and `cancel = true` stops the step, as in Excel. The handler can change the workbook, and can't show a pane.
- All other handlers run soon after the event, as a command of the add-in. Read the cells then, and don't count events.
- An add-in hears `WorkbookOpen` only of workbooks opened after it began to listen.
- `Application.EnableEvents = false` in a macro silences all of them.

### The ribbon

An add-in keeps its ribbon XML and its code. DNA Calc asks an `ExcelRibbon` class or an `ExcelGUI` for its labels, states, lists and
pictures as Excel does, shows the tab, and calls `onAction` when the person uses a control. `Invalidate` makes it ask again. Samples:
[RibbonExample](../../crates/calc-form-pane/dotnet/RibbonExample/RibbonExample.cs) in C# and
[Ribbon.py](../../migration/xloil-linux/python/driver/Ribbon.py) in Python.

What is shown: tabs of the add-in's own and groups in the program's tabs (`idMso="TabHome"`); buttons, toggle buttons, check boxes, menus
(a `dynamicMenu` is filled once, before it opens), split buttons, lists, combo and edit boxes. A gallery is a list, and a label is a button that does nothing.
Entries of the right-click menus (`contextMenus`) show in the menus of a cell, a table's cell, a PivotTable, a row, a column, a sheet tab,
a shape, a picture, a chart and a form control, at the place that `insertBeforeMso` and `insertAfterMso` name; `visible="false"` on one of
Excel's own entries hides it.
Not shown: the File page, tabs that belong to a selection, `startFromScratch`. `ActivateTab` does nothing: the
person chooses the tab.

Pictures are the bytes of a PNG, SVG, GIF, JPEG or ICO file, or one of Office's names (`imageMso`) that DNA Calc has a picture for. In C#
return a `byte[]` or a `Stream`: `System.Drawing` needs Windows. In Python a PIL image works too.

In C the add-in gives the finished XML and gets each use of a control as JSON text. [xlcall.h](../../crates/calc-xll-abi/include/xlcall.h)
describes `xlDnaRibbon`, and [ribbon_addin.c](../../crates/calc-xll-host/tests/fixtures/ribbon_addin.c) uses all of it. In Excel the call answers
`xlretInvXlfn`, so one source can ask and go on without it.

### The information functions (`GET.CELL`, `GET.WORKBOOK`, `GET.DOCUMENT` and the others)

All 19 can be called by their C API numbers (`xlfGetCell` and so on). 13 give real answers: `GET.CELL`, `GET.WORKBOOK`, `GET.DOCUMENT`,
`GET.WORKSPACE`, `GET.WINDOW`, `GET.OBJECT`, `GET.NAME`, `GET.DEF`, `GET.FORMULA`, `GET.NOTE`, `GET.PIVOT.TABLE`, `GET.PIVOT.FIELD` and
`GET.PIVOT.ITEM`. `GET.BAR` gives only the number of the active menu bar, and `GET.LINK.INFO` is `#VALUE!`, as in Excel for a workbook
without DDE links. `GET.CHART.ITEM` and `GET.MOVIE` are always refused. `GET.TOOLBAR` and `GET.TOOL` tell a command of the
toolbars that the add-in made. `DOCUMENTS`, `WINDOWS`, `NAMES`,
`LINKS` and `TEXTREF` answer too. A command may ask them, and a worksheet function that is a macro type (`#` in its type text, `IsMacroType = true` in
Excel-DNA). Any other worksheet function gets `xlretInvXlfn`, as in Excel. A formula in a defined name may use them too.

- Excel recalculates a macro-type function with a reference argument each time, and a change of a format alone doesn't start that.
  This is so here too: press F9 after changing a colour.
- A sheet that isn't named is the active one, and in a defined name the sheet of the formula.
- `GET.WORKSPACE(1)` says `Windows (64-bit) NT 10.00` on every system, because existing add-ins read it to know that they are in Excel
  for Windows. .NET, C and Python have their own ways to tell the real system.
- Folders are those the workbook's macros see (`Workbook.Path`), with a drive letter and backslashes: `GET.DOCUMENT(2)` of `plan.xlsx`
  opened by `dnacalc` is `C:\Users\ada\Workbooks\plan`. A macro can open files by such a path. .NET, C and Python on Linux can't, so
  take the add-in's own folder from `xlGetName`. Without a folder, in the browser for example, the answer is `#N/A`.
- `GET.FORMULA("S1")` is an empty text while a chart sheet is active, as in Excel, though Microsoft's macro reference promises
  the formula of the first series.
- Refused, with the status `xlretFailed`: folders of Excel's own files, the place of a chart's parts inside the chart, the toolbars
  of Excel 95 and their tools, how much of a window shows, and the linked cell's place of a control. `GET.WORKSPACE(26)` is the
  name set in DNA Calc.
- `FORMULA.CONVERT` (`xlfFormulaConvert`) changes a formula between A1 and R1C1. It follows Microsoft's macro reference and
  wasn't compared with Excel's answers.

Our answers were compared with Excel's on one workbook with 6,442 questions: 5,844 (91%) are equal, and most of the others belong
to the computer or to what is refused. Not counted as equal are 152 questions to `GET.CHART.ITEM` that Excel fails and DNA Calc refuses. The questions and answers are in
[tests/fixtures/information](../../crates/calc-host/tests/fixtures/information/README.md), and the add-in that asks them is
[information_addin.c](../../crates/calc-xll-host/tests/fixtures/information_addin.c).

## 5. What does not work, and what to do

| Not there | Do this |
|---|---|
| The registry | read a settings file beside the add-in, or under `$XDG_CONFIG_HOME` |
| `[DllImport]` of Windows libraries, `Declare` | .NET's own classes, or a Linux library |
| COM: `CreateObject`, `win32com`, COM servers, RTD servers registered in Windows | a class of the add-in itself; `ExcelRtdServer` and `xlo.RtdServer` need no COM here |
| `Marshal.ReleaseComObject` | `if (Marshal.IsComObject(x)) Marshal.ReleaseComObject(x);`, right on Windows too: off Windows nothing is a COM object |
| Command bars through `Application.CommandBars` | the ribbon, or `MenuText` |
| xlOil: `attach_pane` with a Qt or Tk window | the ribbon and commands |
| WinForms, in panes and dialog boxes | the same form with our controls: [PORTING_FORMS.md](PORTING_FORMS.md) |
| WPF | a web page pane, or our controls |
| Changing the workbook from a worksheet function. Reading Excel's objects there works with xlOil, in a function that isn't thread-safe; with Excel-DNA it hasn't been tried | a command, as in Excel |
| Events of a sheet about to be deleted, of a workbook that has closed | a button on the ribbon |
| Events that can be stopped, in the web page and in `dnacalc serve` | the app |
| xlOil: a workbook's own functions are seen by all workbooks while it is open | names that say where they belong |

A call that isn't there gives an error in the cell or an exception that names it. None pretends to work. Report the name at
<https://github.com/DnaCalc/DnaCalc/issues>.

## 6. When it fails

| You see | Look at |
|---|---|
| the add-in doesn't load | the reason in the Add-ins window, or on the terminal that started the program. `ldd first.xll` shows a library that is missing |
| `#NAME?` | it isn't loaded, or the function wasn't registered: Excel-DNA and xlOil write why on the terminal |
| `#VALUE!` from C# | an exception. `EXCELDNA_DIAGNOSTICS_SOURCE_LEVEL=Verbose` in the environment writes more to the terminal |
| anything in Python | `XLOIL_LOG=1` writes more; the exception's text is in the cell |
| `libpython3.12.so.1.0: cannot open shared object file` | the Python that is in the file's name is not installed, or is without its library: see section 1 |
| `You must install or update .NET` | the .NET runtime 10 is not there, or `DOTNET_ROOT` doesn't name its folder |
| broken text in C | `-fshort-wchar`, see above |
| your rebuilt add-in still does what it did before | end the program and start it again. An add-in with .NET, live data or functions that answer later stays in memory after it is unloaded, since a thread of its may still run |
| `#N/A` that stays, from a script | the function hadn't answered: a longer `--wait` |

Two rules that prevent most trouble: a worksheet function only turns its arguments into an answer, and anything that
changes the workbook happens in a command.

## 7. How we know

`migration/linux-addins.sh test` loads all of this in the program and compares the results: Excel-DNA's test add-in and 28 samples, xlOil's functions, live
data, commands and events, xlOil's own test workbooks and unit tests, and the first add-ins of this page. It is step 7 of
DNA Calc's nightly build (`tools/xtask/src/nightly.rs`), from the night of 25 December 2026. All three kinds were also tried together in the app's own window. In a
comparison of 26 cells of one Excel-DNA library with Excel for Windows on 23 December 2026, 21 were equal to the last bit; the others need the registry, a Windows library,
COM, or are functions that answer later.

How the two libraries were made for Linux, for who wants to change them: [Excel-DNA](../../migration/exceldna-linux/README.md),
[xlOil](../../migration/xloil-linux/README.md).
