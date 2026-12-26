# COM in xlOil, and what stands in for it on Linux

On Windows xlOil speaks to Excel in two ways: the C API, which is here too, and COM, which is not. This page lists every use of COM in xlOil 0.22.1 (commit
`920c71f5e`), what we put in its place, and which of these stand-ins would serve other add-ins as well. The members were tried on 26 December 2026 with
`xlo.app().to_com()` in `dnacalc`, against DNA Calc's object model.

COM is used in five parts of xlOil: `src/xlOil-COM` (6,600 lines, left out here as a whole except the asynchronous part of RTD), `PyCOM.cpp`,
`PyRibbon.cpp` and `PyImage.cpp` of the Python plugin, and an add-in's own code through `thisApp().com()` or `to_com()`.

## 1. Calls on Excel's objects

xlOil calls these early bound, through the classes that Visual C++ makes from Excel's type library with `#import`. Ours call by name through the C API function
`xlDnaObject`: `host/linux_app.cpp`. Since 26 December an add-in's own code has the same classes, through `thisApp().com()` (section 5, line 1). **Yes** means that DNA Calc's object model answers.

| Object | Members that xlOil uses | Here |
|---|---|---|
| Application | `ActiveCell`, `ActiveSheet`, `ActiveWindow`, `ActiveWorkbook`, `Selection`, `Workbooks`, `Windows`, `Range`, `Run`, `Calculate`, `CalculateFull`, `CalculateFullRebuild`, `Calculation`, `DisplayAlerts`, `EnableEvents`, `ScreenUpdating`, `StatusBar`, `Path`, `Quit` | yes |
| | `Visible` | **no**: not in our object model (dc-4ov5z) |
| | `COMAddIns` | **no**: Windows only (section 2) |
| | `Name` | yes |
| Workbook | `Name`, `Path`, `Application`, `Windows`, `Worksheets`, `Activate`, `Save`, `SaveAs`, `Close`, `Workbooks.Open`, `Workbooks.Add` | yes. The files are the computer's, with the person's rights |
| | `VBProject` | yes, once the person allows it (section 3) |
| Worksheet | `Name`, `Parent`, `Cells`, `Range`, `UsedRange`, `Activate`, `Calculate`, `Worksheets.Add` | yes |
| | `Shapes.Item`, `Shapes.AddPicture2`, `Shape.Name`, `Shape.Delete`, for a picture in a cell | yes, after the calculation instead of in it (`_host_image.py`) |
| Range | `Row`, `Column`, `Rows`, `Columns`, `Cells.Item`, `Areas`, `Address`, `Parent`, `Worksheet`, `Value2`, `Formula`, `Formula2`, `FormulaArray`, `HasFormula`, `Clear`, `SpecialCells`, `Left`, `Top`, `Width`, `Height` | yes |
| Window | `Caption`, `Hwnd`, `Parent`, `Application` | yes. `Hwnd` is 0: there is no window of Windows |
| Collections | `Count`, `Item`, and `_NewEnum` with `IEnumVARIANT` | `Count` and `Item`; xlOil's iterators count |

What xlOil's guide shows with `to_com()` works too: `WorksheetFunction.Sum`, `RTD.ThrottleInterval`, `Names`, `International`, `Evaluate`, `Union`,
`ExecuteExcel4Macro`, `CommandBars.Count`. These say that they are not modelled: `RegisteredFunctions`, `CommandBars.GetEnabledMso`.

## 2. Objects that xlOil gives to Excel

Here xlOil is the COM server and Excel calls it. The host asks in other ways, so none of this needs COM on Linux.

| xlOil implements | For | Here |
|---|---|---|
| `IDTExtensibility2`, registered under HKCU, switched on with `COMAddIns.Item(progid).Connect` | having an add-in object at all, which Excel asks for the ribbon and panes | not needed: `makeComAddin` is an object of the XLL (`host/linux_ribbon.cpp`) |
| `IRibbonExtensibility`, an `IDispatch` with the ribbon's callbacks | the ribbon. `IRibbonControl` and `IRibbonUI` (`Invalidate`, `InvalidateControl`, `ActivateTab`) come from Excel | `xlDnaRibbon`: the XML is evaluated in the add-in, presses come back as a macro |
| `ICustomTaskPaneConsumer`, `CreateCTP`, `_CustomTaskPane` and its events, an ActiveX control (`TaskPaneHostControl`) that holds a window | panes, with Qt, Tk or wx inside | `xlDnaPane`: an empty pane in C++, with title, place, size and visibility. No content, because that is a window of Windows |
| `IRtdServer`, `IRTDUpdateEvent`, a class object registered under a new ProgID | live data and asynchronous functions | the `DnaCalcRtd*` exports (`host/linux_rtd.cpp`). ProgIDs are names here and nothing is registered |
| `AppEvents` through `IConnectionPoint::Advise` | 22 events | `xlDnaObject` with `listen` (`host/linux_app.cpp`). Not told: `WorkbookAfterClose`, `WorkbookRename`, `WorkbookAddinInstall`, `WorkbookAddinUninstall` |
| `IPictureDisp` from a PIL image (`OleCreatePictureIndirect`) | pictures of ribbon buttons | the picture as PNG in `getImage`'s answer. Python only |

## 3. The VBA editor's objects

`WorkbookScopeFunctions.cpp` writes a module `xlOil__linked__` into the workbook, with a VBA function for each Python function that belongs to
the workbook: `VBProject.VBComponents` with `Item`, `Add`, `Remove`, `Count`, and `CodeModule` with `InsertLines`, `DeleteLines`, `CountOfLines`. Each VBA function calls
xlOil by `Declare`.

Since 27 December this works here too, with xlOil's own sources: `WorkbookScopeFunctions.cpp`, `ComVariant.cpp` and `LocalFunctions.cpp` are compiled against
`excel_classes.h`, which has the `VBIDE` classes. Only the workbook sees its functions. What it took, all of it there for other add-ins too:

- DNA Calc's `VBProject`, and cells that call VBA which an add-in has just written.
- The `VARIANT`, `BSTR` and `SAFEARRAY` that VBA hands to a library are the ones of `excel_com.h`. An object in one, such as the `Range` of an argument, is
  an `IDispatch`, and `Excel::RangePtr` takes it.
- `Lib "xloil.dll"` finds `libxloil.so`, because the add-in has loaded it.
- While VBA runs the library, the C API and Excel's objects answer as in a command, or as in a worksheet function when a cell called the VBA.

It needs what it needs in Excel: macros at Unguarded, and the person's leave to change macro code (Macro security in the app, `--macro-code-access` with
`dnacalc run`). Without them `host/linux_local_functions.cpp` registers the functions as the add-in's. All workbooks see those, and the log says why.
A workbook that was saved with the module and is opened without that leave shows `#VALUE!`, since xlOil can't write its module again.

## 4. The connection, threads and values

| On Windows | Here |
|---|---|
| `AccessibleObjectFromWindow` on Excel's window gives the running Application | object number 0 of `xlDnaObject` is the Application that runs the add-in |
| `Application(new)`, `Application(caption)`: starts or finds another Excel (`CoCreateInstance`) | an exception: there is only the DNA Calc that runs the add-in |
| Calls must be on Excel's main thread, and fail while Excel is busy (`RPC_E_SERVERCALL_RETRYLATER`): a hidden window and retries | a queue and `DnaCalcPostMacro` (`host/linux_thread.cpp`). A call never finds the host busy |
| `VARIANT`, `SAFEARRAY`, `BSTR`, `CURRENCY`, `DATE` | the same types in `crates/calc-object-model/cpp/excel_com.h`; they travel as `xlDnaObject`'s letters |
| `_com_error` with `HRESULT` | an exception with the text of Excel's error |
| Python: `win32com` or `comtypes` wraps the pointer; `win32com.client.constants` | `python/host/_host_com.py`: members by name, named arguments, `GetAddress(False, False)`, dates, `xloil.constants` |

## 5. Which of these would be worth offering to every add-in

Three kinds of stand-in exist already, and are used by all: `xlDnaObject` (C, C++, Python), the C# library with Excel's names, and CalcVBA's own classes for
`CreateObject` in macros.

| | What it gives | Who needs it | State |
|---|---|---|---|
| 1. **Excel's classes for C++**, a header made from our description of the object model, in the place of `#import` | `thisApp().com().Range[L"A1"]->NumberFormat = L"0.00"` compiles as it is written for Windows, in any C++ add-in, and most of `AppObjects.cpp` and `ExcelRange.cpp` of xlOil could stay as they are | C++ add-ins that use COM, with xlOil or without | **done**: `cargo xtask object-library --cpp <folder>` writes `excel_classes.h`, beside `crates/calc-object-model/cpp`. Properties need clang; g++ has `GetX` and `PutX`. xlOil's own `CallbackTest.cpp` compiles unchanged and works. Not there: events, `_NewEnum`, `CreateInstance`. `AppObjects.cpp` and `ExcelRange.cpp` stay ours for now |
| 2. **`VBProject`** in the object model: modules, their text, adding and removing | workbook functions of xlOil as on Windows, and the old module goes | macros and COM add-ins that write code | **done**: section 3 |
| 3. **Files for add-ins' calls**: `Shapes.AddPicture2`, `Workbooks.Open` by an add-in | with a picture queued to follow the calculation, `insert_cell_image`: matplotlib and PIL pictures in cells | Excel-DNA and Python | **done**: `crates/calc-skin-host/src/computer_files.rs` for commands of every native add-in, `python/host/_host_image.py` for pictures |
| 4. **`win32com.client` for Python**: `Dispatch("Excel.Application")`, `constants`, `gencache` in front of `_host_com.py` | Python code that asks for Excel by win32com runs unchanged | xlOil users' own modules, and PyXLL's examples | `_host_com.py` does the work; the module and the name are missing. Under Windows compatibility only, since `win32com` promises all of COM |
| 5. **`Application.Visible`**, an empty **`COMAddIns`**, `RegisteredFunctions`, the event `WorkbookAfterClose` | fewer exceptions in ordinary code | all | small |

**CalcVBA's stand-ins** (`Scripting.Dictionary`, `FileSystemObject`, `VBScript.RegExp`, `ADODB.Stream`, MSXML, `WScript.Shell`, some of .NET's classes) are used by nothing in xlOil.
Python, C++ and C# have their own of each. Only .NET add-ins that call `CreateObject("Scripting.Dictionary")` late bound would gain, so this isn't worth
building until one turns up.

Not worth a stand-in: ActiveX controls and `AttachWindow`, another Excel through `CoCreateInstance`, and `AccessibleObjectFromWindow`. They need Windows itself.
