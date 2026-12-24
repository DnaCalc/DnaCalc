# Panes of add-ins: which way to build one

For an add-in's author who wants one add-in for Excel on Windows and for DNA Calc on Windows, Linux and in a browser.
A pane sits beside the sheet and talks to it both ways. There are three ways to make one.

| | The pane is | The add-in is | In Excel it needs |
|---|---|---|---|
| Web page pane | one HTML page with its own script | C# with Excel-DNA, or C | WebView2, and an Excel-DNA custom task pane |
| CalcForms pane | a form described in code, drawn by DNA Calc's own library | C# with Excel-DNA, or C | `CalcFormsPane.dll` (`crates/calc-form-pane`) |
| Office Add-in | web pages | JavaScript with Office.js | Office's own support, and a manifest |

Choose the web page pane when you know HTML or want a chart or a rich view, CalcForms for a form of the kind VBA has,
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
- No `AddHostObjectToScript`, and no `ExecuteScriptAsync`: send messages.
- No WinForms or WPF controls beside the browser.
- The page speaks first, and the add-in answers. A message to a page that isn't there yet is lost.

A message of the page runs a command of the add-in, so the workbook can be read and changed in it. A long page or message
goes in pieces of 32,767 characters, which HtmlPane.cs does.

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
- The controls are the common ones: label, text field, button, check box, drop-down, list with columns, and those that
  `apps/dna-forms/src/wire.rs` names. There is no picture or chart: a web page pane has those.
- The keys stay in the pane while it has the focus. Escape gives them back to the sheet.
- A change that an add-in makes in Excel empties Excel's undo list, from a pane as from any command.
- In Excel, a form that is higher than the pane isn't scrolled. In DNA Calc it is.
- `CalcFormsPane.dll` is 42 MB. In the page the library is there already, and a pane shows in about 0.1 seconds.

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

A content add-in, which Excel places on the sheet, is a pane beside it here. Dialogs, an add-in's ribbon buttons and the
missing parts above are open (dc-tk14c). A member that isn't there is refused with an error; none pretends to work.

## WinForms and WPF

The WinForms and WPF of .NET run on Windows only. Other projects redraw them on other systems. They are third-party
options and no part of DNA Calc.
