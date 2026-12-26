# Custom task panes, and WebView2 in them

A custom task pane is Office's way for a COM add-in, Excel-DNA's among them, to put a control of its own beside the sheet
(`ICTPFactory.CreateCTP`). Most new ones hold Microsoft's WebView2. This says how DNA Calc has them, what an add-in's author
changes, and which of Office's faults we copy. Other ways to make a pane: [ADDIN_PANES.md](ADDIN_PANES.md).

## Where each part runs

| | Control | Who draws it |
|---|---|---|
| Windows app, the add-in as built for Excel | any ActiveX, WinForms or WPF control, the real WebView2 | the control itself, in a window over DNA Calc's page |
| Linux app and browser, the add-in built again | the controls of DnaCalc.Forms, which have the names of Windows Forms, and `WebView2` | DNA Calc's page |

What such controls can do: [PORTING_FORMS.md](PORTING_FORMS.md).

In both the page draws the frame: the title, the cross, the edge that sizes it. There is one kind of pane: what an add-in says by
`xlDnaPane` (`crates/calc-xll-abi/include/xlcall.h`), and what CreateCTP asks for, come to the same place
(`crates/calc-skin-host/src/form_panes.rs`, `apps/dna-kit/src/form_panes.rs`).

- Docked at the left, top, right or bottom, or floating. The person drags the title away from the edge and to another, or double
  clicks it to float the pane and to put it back, and sizes a floating pane by its right edge and lower right corner.
  `DockPositionRestrict` holds for the person, not for the add-in. Panes at the top and bottom go over the whole width. The formula
  bar and the sheet tabs stay outside, where Excel has a pane beside its formula bar.
- The person's cross hides the pane: `Visible` is False then and `VisibleStateChange` fires. The add-in shows it again.
- In the Windows app `Width` and `Height` are pixels at 100 % scaling, with Excel's own rules, measured in Excel 16.0.20729 on 26 December
  2026 (`crates/calc-com-host/src/pane_sizes.rs`): a new pane says 0 by 0, and is 216 wide when it is first shown. At a side
  `Width` can be set, 80 at least, and `Height` is what the window gives and can't be set; at the top or bottom the other
  way round. A pane keeps its depth when it goes to another edge. A floating pane starts at 216 by 242. A docked pane
  is at most 976 wide on a screen of 1,920, whatever the window; that this is half the screen and 16 is a guess from one screen.
- Off Windows they are in points still. A pane at the side has no height there: reading it gives 0 and setting it fails.

## WebView2 off Windows

`crates/calc-form-pane/dotnet/WebView2` has the classes `Microsoft.Web.WebView2.WinForms.WebView2` and `CoreWebView2` under
Microsoft's names, so that the add-in's code and its Designer file stay as they are. The project refers to it in place of
Microsoft's package. `dotnet/WebViewPane` is an example with one source for Excel and DNA Calc.

What the author changes, tried with [BrowserPane](https://github.com/govert/BrowserPane), whose source files compile unchanged:
- the project gets a second target, `net10.0`, that refers to `DnaCalc.WebView2.csproj` and Excel-DNA's packages for Linux, as
  `WebViewPane.csproj` does;
- the `.dna` file needs no list of libraries: Excel-DNA's packages for Linux pack the libraries that the project refers to;
- a `.dna` file names one runtime (`RuntimeVersion`: v4.0 for the .NET Framework, v6.0 for .NET). A project for both keeps the
  `.dna` file for one, and gives the other build an `ExcelAddInFileName` of its own and `None Remove`, as `WebViewPane.csproj`
  does: Excel-DNA's package then writes that `.dna` file itself;
- the pages come with the add-in: as text, as a resource or in a folder.

Works as in WebView2:
- `EnsureCoreWebView2Async`, `CoreWebView2Environment.CreateAsync` (its folder and options are not used), `Source`, `Navigate`,
  `NavigateToString`, `Reload`, `GoBack`, `GoForward`, and the events from `NavigationStarting` to `NavigationCompleted`;
- `PostWebMessageAsJson`, `PostWebMessageAsString`, `WebMessageReceived`; in the page `chrome.webview`;
- `ExecuteScriptAsync`, `AddScriptToExecuteOnDocumentCreatedAsync`;
- `AddHostObjectToScript`: the page awaits `chrome.webview.hostObjects.name.Member(...)`, as it should in Excel too;
- `SetVirtualHostNameToFolderMapping` and addresses of files: the page gets the files of the folder, at most 32 MB, and its
  `fetch` reads them.

Differs:
- **No network.** The page is in a sandboxed frame that reaches the add-in alone. An address of the web shows a line that says so, and
  `NavigationCompleted` has `IsSuccess` False. An add-in that wants data from the web fetches it in C# and posts it.
  A site such as Bing can't be shown so in any case: most sites refuse to be in a frame.
- It shows in a pane, not yet in a dialog box (`Form.ShowDialog`).
- `hostObjects.sync` throws: nothing in a page may wait for the add-in here.
- No `WebResourceRequested`, downloads, printing, cookies, DevTools or new windows. They are not in the assembly, so the compiler
  tells you.
- JavaScript modules that import each other by relative names don't find each other. Give the page one bundled script.

## Office's faults in such panes, and what we do

Office's panes have faults that add-ins work around. For each: whether DNA Calc behaves the same, and what the workaround
does here. Govert, 25 December 2026: not to copy the fault of the focus.

| | In Office | DNA Calc | The workaround here |
|---|---|---|---|
| 1 | A click in the web page doesn't bring the keyboard: typing goes to the sheet, or after a click in the sheet to the page. Excel keeps its own idea of where the focus is ([WebView2Feedback 951](https://github.com/MicrosoftEdge/WebView2Feedback/issues/951), open since 2021) | not copied: the keyboard goes where the person clicks | On WM_PARENTNOTIFY the control calls `webView.Focus()` ([BrowserPane](https://github.com/govert/BrowserPane)): harmless, the focus is there already |
| 2 | The same, worked round by `COREWEBVIEW2_FORCED_HOSTING_MODE` or `--enable-features=msWebView2BrowserHitTransparent` | not copied | Changes how the add-in's own WebView2 takes keys, as in Excel. DNA Calc's page is started before any add-in loads |
| 3 | The same, worked round by a mouse hook or timer that calls SetFocus on Excel's window EXCEL7 or SetForegroundWindow | not copied | Works: EXCEL7 is there and passes the keyboard to the sheet |
| 4 | F6 doesn't leave a pane with WebView2 | not copied: F6 leaves the pane, unless its page uses the key | None needed |
| 5 | SetFocus on EXCEL7 from a pane gives the sheet the focus, but typing opens no cell; only F6 does it (measured, Excel 16) | not copied: the sheet takes keys at once | Pressing F6 until EXCEL7 has the focus stops at the first press |
| 6 | Tab, arrows and access keys reach a control only through its `IOleInPlaceActiveObject` | the same, this is how ActiveX works | |
| 7 | Excel takes the focus back while it starts, so a pane shown then loses it | not copied | Setting the focus again a moment later: harmless |
| 8 | A pane's window is made for the scale of the main display and stretched on another; a control isn't told when the scale changes ([Microsoft](https://learn.microsoft.com/office/client-developer/ddpi/handle-high-dpi-and-dpi-scaling-in-your-office-solution)). WebView2 can be misplaced on mixed displays ([820](https://github.com/MicrosoftEdge/WebView2Feedback/issues/820)) | the same, since forms are laid out for it | Setting the thread's mixed hosting: harmless |
| 9 | The wheel and the lists of WPF combo boxes go to Excel or close at once | not copied | A window style for the popup: harmless |
| 10 | While a cell is edited the object model refuses calls (0x800AC472) and the pane is disabled | calls are refused the same | Waiting and trying again works. `QueueAsMacro` is better in both |
| 11 | Office sets `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` for its process, so a user data folder shared with another program fails with 0x8007139F ([5770](https://github.com/MicrosoftEdge/WebView2Feedback/issues/5770)) | not copied: DNA Calc sets no such variable | A folder of the add-in's own is right in both |
| 12 | A pane belongs to one workbook window, so add-ins keep one for each `ActiveWindow.Hwnd` | one window shows all workbooks, and a pane stays when the person goes to another workbook | Keeping one for each window makes one pane |
| 13 | A floating pane opens far too small | the same: 216 by 242, or what the add-in said | Setting the size again: harmless |
| 14 | A write by the add-in empties the undo list | not copied, see [ADDIN_PANES.md](ADDIN_PANES.md) | |
| 15 | 64-bit Excel 2010 crashes when an add-in ends with panes open | not copied | Deleting them in OnDisconnection: right in both |

In the Windows app a pane with Windows Forms controls, of a VSTO add-in, was tried on 26 December 2026: it opens, closes, shows its controls
in Windows' own colors, and they work. The rest of the app's column is what the code intends until the tests on Windows
say so: WebView2, keys, sizes and floating. Still to be measured in Excel: the order of `CTPFactoryAvailable` among the calls at the start.

## In the Windows app

- `crates/calc-com-host/src/office/panes.rs`: the factory and the pane as COM objects, given to the add-in in
  `CTPFactoryAvailable` just after `OnConnection`.
- `platform/calc-platform-desktop/src/task_pane.rs`: the control in a window of its own, a child of the outermost one. Windows'
  `atl.dll` is its container, and each key message is offered to it before it is dispatched.
- `apps/dna-calc-desktop/src/app/native_panes.rs`: brings the two together with the frame in the page. The page says ten times a
  second where the room for the window is, when that has changed. While a menu or a dialog covers a part of it the window is hidden, since
  it would stand over them.
