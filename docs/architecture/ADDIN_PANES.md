# Panes of add-ins: which way to build one

For an add-in's author who wants one add-in for Excel on Windows and for DNA Calc on Windows, Linux and in a browser.
A pane sits beside the sheet and talks to it both ways. There are four ways to make one.

| | The pane is | The add-in is | In Excel it needs |
|---|---|---|---|
| WebView2 in a custom task pane | the add-in's own user control with Microsoft's WebView2 in it, as in most Excel add-ins | C# with Excel-DNA | WebView2 |
| Web page pane | one HTML page with its own script | C# with Excel-DNA, or C | WebView2, and an Excel-DNA custom task pane |
| CalcForms pane | a form of Windows Forms with its Designer file ([PORTING_FORMS.md](PORTING_FORMS.md)), or one described in code; drawn by DNA Calc's own library | C# with Excel-DNA, or C | `CalcFormsPane.dll` (`crates/calc-form-pane`) |
| Office Add-in | web pages | JavaScript with Office.js | Office's own support, and a manifest |

If the add-in has a pane with WebView2 already, keep it: [CUSTOM_TASK_PANES.md](CUSTOM_TASK_PANES.md) says what it needs. In a new add-in,
choose the web page pane when you know HTML or want a chart or a rich view, CalcForms for a form of the kind VBA has,
and an Office Add-in when the whole add-in is JavaScript already.

## Web page panes

`crates/calc-form-pane/dotnet/HtmlPane.cs` is one source for both programs, and `HtmlPaneExample` an add-in: a chart whose
bars change the cells when they are dragged. In Excel it uses Microsoft's WebView2, in DNA Calc the C API function
`xlDnaPane` (`crates/calc-xll-abi/include/xlcall.h`).

What moves without a change:
- the page, and WebView2's messages: `chrome.webview.postMessage(value)` and its event `message`;
- the C# that answers a message, when it works with the workbook by the C API (`ExcelReference`, `XlCall`) and inside
  `InCommand`.

What must be different from a common WebView2 pane:
- Everything is in the page: scripts, styles, pictures. In DNA Calc the pane has no network and no addresses of its own.
- No `AddHostObjectToScript`, and no `ExecuteScriptAsync`: send messages. With controls beside the page or with those two, use the
  WebView2 classes of [CUSTOM_TASK_PANES.md](CUSTOM_TASK_PANES.md).
- The page speaks first, and the add-in answers. A message to a page that isn't there yet is lost.

A message of the page runs a command of the add-in, so the workbook can be read and changed in it. A long page or message
goes in pieces of 32,767 characters, which HtmlPane.cs does.

Undo:
- DNA Calc undoes and redoes what a pane's message wrote as it does a person's edit, when it wrote contents and formats of
  cells. What the person did before it stays in the list. This holds for an Office Add-in's pane too. After other
  changes, such as a new sheet, "Restore workbook before" is there instead.
- Excel empties its undo list when any add-in writes by the C API or the object model, and an add-in can't prevent that.
  It can put one step of its own there: call `OfferUndo(text, command)` last, with a command that puts the old values back. Only the last
  change of the pane can be undone so.

Following the sheet: the example draws its chart again when anything changes the cells, be it a person, a macro, another
add-in or Undo. It listens as any Excel-DNA add-in does, and the lines are the same for both programs:

    var excel = (Application)ExcelDnaUtil.Application;
    excel.SheetChange += (sheet, target) => Follow();
    excel.SheetCalculate += sheet => Follow();

- `SheetChange` tells of cells that were written, `SheetCalculate` of formulas that have new values. Most panes need both.
- `Application` is that of the package `ExcelDna.Interop` in Excel. For DNA Calc it is that of the library that
  `cargo xtask object-library` writes, and Excel-DNA's `linux` branch connects the two.
- Excel calls the handler within the change, and allows no C API call in it: work inside `InCommand`. DNA Calc runs the handler
  as a command of the add-in soon after the change. When it runs, a second change can already have been made, so read the cells
  and don't count events. Calculations that wait to be told are told once.
- The other events, of windows, of saving and closing, are in [LINUX_ADDINS.md](LINUX_ADDINS.md#events). Those with a `Cancel` run
  their handler at once, and need the app: in a web page and in `dnacalc serve` listening to one is refused with an error.
- While a macro has set `Application.EnableEvents` to False, neither program tells of anything, and nothing is told later.
  The chart is behind until the next change, so a pane that must be right offers a button to read the cells again.
- In manual calculation a typed cell shows at once, and formulas after F9.
- A pane that only follows leaves Excel's undo list whole.
- What the pane writes comes back as an event too. The example posts a chart only when it differs from the last one.

Escape or F6 in the pane gives the keys back to the sheet, unless the page's script has called `preventDefault` for it.

A command whose name begins with an underscore is the add-in's own: DNA Calc doesn't offer it in the Add-ins window.

What Excel does (16.0, 24 December 2026): while a cell is being edited, what the pane writes waits until the edit ends, so
pane and sheet differ until then. A page that is opened again starts anew, so let the add-in keep what the page needs, as the example does.

## CalcForms panes

`crates/calc-form-pane/dotnet/FormPane.cs` is one source for both programs. `OrderPane` is a small example, `Data` a whole
add-in: worksheet functions over a SQLite database, and a pane that writes them. An author derives a class from
`FormPane`, draws the form from its own fields in `Draw`, and changes the fields in `Happened`. After each event the form is
drawn again, and only what differs changes on the screen.

What moves without a change:
- all of the form and its events. There is no designer and no file for the form: places are given in points;
- C# that changes the workbook, inside `InCommand`. It may use `ExcelReference` and `XlCall`, or
  `ExcelDnaUtil.Application`. For that, the page's build needs the library that `cargo xtask object-library` writes.

What to know:
- Controls as objects with properties and events, dialog boxes and message boxes are in `dotnet/Forms`:
  [PORTING_FORMS.md](PORTING_FORMS.md).
- The controls are the common ones: label, text field, button, check box, drop-down, list with columns, and those that
  `apps/dna-forms/src/wire.rs` names. There is no picture or chart: a web page pane has those.
- The keys stay in the pane while it has the focus. Escape gives them back to the sheet.
  In Excel it goes by F6, Excel's own key from part to part of its window. `SetFocus` with Excel's window isn't enough in
  any pane, one of WinForms included: the sheet has the focus then, but typing opened no cell in our tests of Excel 16.
- A change that an add-in makes in Excel empties Excel's undo list, from a pane as from any command.
- In Excel, a form that is higher than the pane isn't scrolled. In DNA Calc it is.
- `CalcFormsPane.dll` is 24 MB. In the page the library is there already, and a pane shows in about 0.1 seconds.

## Office Add-ins

DNA Calc has an Office.js of its own (`crates/calc-office-js`). An add-in is a .zip with its manifest and files. A file that
the manifest names by a web address is looked for in the .zip by the end of that address. Microsoft's samples
(github.com/OfficeDev/Office-Add-in-samples), unchanged and tried in Chrome on 24 December 2026:

| Sample | Result |
|---|---|
| hello-world/excel-hello-world | works |
| excel-estimation-game | works |
| hello-world/excel-content-hello-world | works; its published `dist` folder lacks one script, which `content.js` of the source is |
| excel-content-add-in | works: four tables made, filled and read, a row added from the form |
| office-add-in-save-custom-settings | the page shows; settings kept in the workbook are missing |
| excel-data-types-explorer | the page shows; it takes jQuery from the web, which a pane can't, and `valuesAsJson` is missing |
| excel-insert-file | the page shows; `insertWorksheetsFromBase64` is missing |
| excel-content-data-visualization | bindings are missing |

A content add-in, which Excel places on the sheet, is a pane beside it here. Its ribbon buttons stand on the ribbon where
the manifest puts them. Dialogs and the missing parts above are open (dc-tk14c). A member that isn't there is refused with an error; none pretends to work.

## WinForms and WPF

The WinForms and WPF of .NET run on Windows only. An ordinary form of WinForms, in a pane or as a dialog box, is ported with
its Designer file unchanged: [PORTING_FORMS.md](PORTING_FORMS.md). That is the way we support.

Other projects draw them again on other systems. They are third-party
options and no part of DNA Calc: an add-in that uses one brings it along, and it works through the same web page pane.

Tried: WinForms-NT of the Ice Tea Group (MIT, a preview in December 2026). An ordinary UserControl with a grid, a tree, a
combo box and a date picker shows in a pane in Chrome after 1.5 s, a key is drawn after 10 to 20 ms, and its button
writes to the sheet. The add-in is a file of 14 MB. How it is joined:
- The library's own mode without blocking calls runs in the add-in's Worker, one turn for each message of the pane, so
  that the add-in's code can use the workbook.
- What the library would do to a web page (windows, pictures, cursor) goes to the pane's page as one message, the
  pictures compressed, and the library's own script draws it there and sends back what the person did.
- Excel-DNA's `linux` branch lets an add-in publish with a library's own project SDK (`ExcelDnaBrowserSdk`).

An author changes little: questions and forms are awaited (`MessageBox.ShowAsync`, `ShowDialogAsync`), and ActiveX,
Windows API calls and control libraries that use them stay behind. Without a message or a Timer of the pane nothing is
drawn, so a download that ends shows at the next event. WPF-NT of the same group was only tried by itself, not in a pane.
