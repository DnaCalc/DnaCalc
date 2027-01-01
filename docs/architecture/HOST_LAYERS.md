# Host layers: the skin, the object model, the session and the runtime

Status: revised after independent review (bead dc-k4jeh, 2026-12-01). Draft written against
`edabc557c`; revision checked against master `182908799` (no code changed between the two). Reviews:
hlr2 (Opus 5.5, blind pass first: `codex-runs/hlr2/phase1-blind.md`, then `review.md`) and hlr1
(Gemini Neon xhigh, `codex-runs/hlr1/review.md` on dna-firehorse). Every finding used here was
re-checked against the code; Appendix A records what was accepted, rejected and left open. Adds the
owner's on-demand promotion requirement (dc-j5c2s, section 6). dc-jq042 waits on the construction
milestone of section 8.2; dc-9cbv9 (one registry) and dc-87f1t (the call stack) are inside it (8.3).

This document answers the owner's objections of 2026-12-01 to the layer diagram of
`docs/design/hosting-api/guide.html` (the "Where it sits" figure) and `docs/architecture/HOSTING_API.md`
section 3:

1. The skin layer has an active cell just as the object model has `ActiveCell`. What do the skin
   layer and `calc-object-model` share, and how do they relate?
2. The skin layer cannot sit beside the host runtime without talking to it. How is the application
   constructed?
3. Before more refactoring, the details behind the picture must be right.

The short answer:

- **View state is object-model state.** Windows, the active sheet, the selection, the active cell,
  scroll position, zoom, panes and the display flags are members of Excel's object model, and they
  exist in a hidden or automated Excel too. The layer under the faces holds them once, in one window
  table in the runtime. "No user interface" is right for seam 1; "no view state" is right for seam 1
  too, because the view state moves up into the runtime, not into the page.
- **The skin is a face, like COM.** It translates its wire onto the same runtime commands the
  object model's members translate onto. The skin and the object model share the window table, the
  application state, the command entry, the history and the change feed; neither calls the other.
- **The runtime is built first and the UI attaches to it.** Today the page's worker owns the
  workbook session and the object model reaches it through the page (section 4). That order inverts
  first (section 8.2), before COM out of process, the surrogate, the hosting API and page reloads can
  work on one session.
- **Upper tiers are optional and lazy.** A hosting-API session runs with no object model, no window
  records and no UI. Each appears on first use on the running runtime (section 6), and results are
  the same with or without them.

Sources are marked: **[doc]** Microsoft's public object-model, C API or Office.js reference;
**[ECMA]** the published SpreadsheetML format (ECMA-376 Part 1: `bookViews`/`workbookView`,
`sheetView`, `pane`, `selection`); **[rec]** an Excel answer recorded in this repository (with a note
where only a summary is committed); **[open]** not established and listed as a probe in section 9.
No Excel fact here comes from anywhere else (`docs/plan/CLEAN_ROOM.md`).

---

## 1. Excel's own model as the reference

### 1.1 The members

| Object | View members (abridged) | Source |
|---|---|---|
| `Application` | `ActiveWindow`, `ActiveWorkbook`, `ActiveSheet`, `ActiveCell`, `ActiveChart`, `Selection`, `Windows`, `Goto`, `PreviousSelections`, `ScreenUpdating`, `StatusBar`, `DisplayStatusBar`, `DisplayFormulaBar`, `DisplayAlerts`, `Interactive`, `Ready`, `EnableEvents`, `EnableCancelKey`, `Calculation`, `CalculationState`, `CutCopyMode`, `Undo`, `OnUndo`, `OnRepeat`, `OnKey`, `OnTime`, `Visible`, `UserControl`, `WindowState`, `Caption`, `Hwnd`, `Cursor`, `Dialogs`, `InputBox`, `GetOpenFilename`, `FileDialog`, `ReferenceStyle`, `MoveAfterReturn`, `FindFormat`, `ReplaceFormat` | [doc] |
| `Window` | `ActiveCell`, `ActiveSheet`, `ActiveChart`, `ActivePane`, `Selection`, `RangeSelection`, `SelectedSheets`, `ScrollRow`, `ScrollColumn`, `VisibleRange`, `UsableWidth`, `UsableHeight`, `PointsToScreenPixelsX/Y`, `RangeFromPoint`, `Panes`, `Zoom`, `FreezePanes`, `Split`, `SplitRow`, `SplitColumn`, `SplitHorizontal`, `SplitVertical`, `DisplayGridlines`, `GridlineColor`, `DisplayHeadings`, `DisplayFormulas`, `DisplayZeros`, `DisplayOutline`, `DisplayRightToLeft`, `DisplayWorkbookTabs`, `TabRatio`, `ScrollWorkbookTabs`, `DisplayHorizontalScrollBar`, `DisplayVerticalScrollBar`, `View`, `WindowState`, `Visible`, `Caption`, `WindowNumber`, `Index`, `Hwnd`, `NewWindow`, `Activate`, `ActivateNext`, `ActivatePrevious`, `Close`, `SmallScroll`, `LargeScroll`, `ScrollIntoView` | [doc] |
| `Pane` | `Index`, `ScrollRow`, `ScrollColumn`, `VisibleRange`, `Activate`, `SmallScroll`, `LargeScroll`, `ScrollIntoView`, `PointsToScreenPixelsX/Y` | [doc]; not yet in `crates/calc-object-model/descriptor/excel.json` |
| `Workbook` | `Windows`, `NewWindow`, `Activate`, `ActiveSheet`, `ActiveChart`, `ProtectWindows`, `IsAddin` (no window), events `WindowActivate`, `WindowDeactivate`, `WindowResize`, `SheetSelectionChange`, `SheetActivate`, `SheetDeactivate`, `SheetBeforeDoubleClick`, `SheetBeforeRightClick`, `SheetFollowHyperlink` | [doc] |
| `Worksheet` | `Activate`, `Select(Replace)`, `ScrollArea`, `EnableSelection`, events `SelectionChange`, `Activate`, `Deactivate`, `BeforeDoubleClick(Cancel)`, `BeforeRightClick(Cancel)`, `FollowHyperlink` | [doc] |
| `Range` | `Select`, `Activate`, `Show`, `Find` (saved settings, below) | [doc] |
| C API | `xlcSelect`, `xlcActivate`, `xlcWorkbookActivate`; commands with an omitted reference act on the selection (`xlcFormula`, `xlcClear`); `xlcEcho` is ScreenUpdating; `xlcMessage` is the status bar; `XlSRef12` operands are on the active sheet | [doc] (summarised in `docs/architecture/API_FACES.md` 4.1-4.2; `crates/calc-host/src/c_api_commands.rs:102-106` maps `xlcSelect`, `xlcMessage`, `xlcEcho`) |
| Office.js | `Workbook.getActiveCell`, `getSelectedRange`, `Worksheet.activate`, `Range.select`, `onSelectionChanged`, `WorksheetFreezePanes` | [doc] (`docs/architecture/OFFICE_JS_MAP.md`) |

The documented definitions make the dependency explicit: `Application.ActiveCell` is the active
cell "in the active window (the window on top) or in the specified window"; `Application.Selection`
is the selected object of the active window and its type depends on what is selected (a `Range`, a
shape, a chart element, or `Nothing`); `Window.RangeSelection` is the selected cells "even if a
graphic object is active or selected" [doc]. So the application's view members are derived from the
active window, and a window holds them. `Application.WindowState`, `Caption` and `Hwnd` describe the
application frame, not the active window [doc].

`Range.Find` saves `LookIn`, `LookAt`, `SearchOrder` and `MatchByte` for the next call, and the
saved values are the same settings the Find dialog box shows: setting one changes the other [doc].
That makes the Find settings shared state between the object model and the UI.

### 1.2 Which state lives where

The file format stores one `workbookView` per window and, per sheet, one `sheetView` per
`workbookView` (attribute `workbookViewId`), holding that window's selection, active cell, panes,
top-left cell, zoom, display flags and whether the sheet is in the window's selected group
(`@tabSelected`) [ECMA].

| Scope | State | Source |
|---|---|---|
| **Application** | the open workbooks; the window order (which window is active); `ScreenUpdating`, `EnableEvents`, `DisplayAlerts`, `Interactive`, `StatusBar`, `Cursor`, `CutCopyMode`, `Calculation`, `Iteration`, `MaxIterations`, `MaxChange`, `CalculationState`, `CalculateBeforeSave`, `MultiThreadedCalculation`, `DefaultFilePath`, `ReferenceStyle`, `MoveAfterReturn`, `EnableCancelKey`, `Visible`, `UserControl`, `Ready`; the `OnKey` and `OnTime` registrations; the saved Find settings; the undo list (`Undo` "cancels the last user-interface action"); the modal state while code shows a dialog | [doc]. Calculation settings are application-wide in the object model while the file stores them per workbook (`calcPr`) [doc]+[ECMA]; how Excel picks them when several workbooks open is [open] |
| **Window** | which workbook it shows; its active sheet (`workbookView/@activeTab`); `Visible` (`@visibility`), position and size (`@xWindow`, `@yWindow`, `@windowWidth`, `@windowHeight`), minimised (`@minimized`); `DisplayWorkbookTabs`, `DisplayHorizontalScrollBar`, `DisplayVerticalScrollBar` (`@showSheetTabs`, `@showHorizontalScroll`, `@showVerticalScroll`), `TabRatio` (`@tabRatio`), first visible tab (`@firstSheet`) | [ECMA]. `Caption` and the maximised state have no `workbookView` attribute: [doc] only, persistence [open] |
| **Window × sheet** | selected group membership (`sheetView/@tabSelected`); selection and active cell (`selection/@activeCell`, `@sqref`, `@pane`); scroll position (`@topLeftCell`, `pane/@topLeftCell`); panes, freeze and split (`pane/@xSplit`, `@ySplit`, `@state`, `@activePane`); zoom (`@zoomScale`); `DisplayGridlines`, `DisplayHeadings`, `DisplayFormulas`, `DisplayZeros`, `DisplayOutline`, `DisplayRightToLeft`, gridline colour; view mode (`@view`) | [ECMA]; the object model exposes these on `Window` for its active sheet [doc] |
| **Workbook** | its windows; sheets, names, styles; calculation settings as saved | [doc], [ECMA]. `Saved` and `ReadOnly` are object-model state with no file attribute [doc] |
| **Sheet** | visibility (visible, hidden, very hidden: per sheet, not per window); protection; tab colour | [doc], [ECMA]. `ScrollArea` and `EnableSelection` are [doc]; ECMA-376 has no attribute for them, and whether Excel keeps them across save and reopen is [open] |
| **Invocation** | `Application.Caller`, `ThisCell` (per worksheet-function call); `ThisWorkbook` (the workbook whose code is running) | [doc] |

Two consequences matter for the design:

- **Each sheet remembers its own selection, per window.** A sheet that is not active keeps the
  selection and scroll position its `sheetView` holds, and shows them again when activated [ECMA
  for what is saved; the in-session behaviour is a probe, section 9]. DNA Calc models the per-sheet
  memory for its one implied window (`crates/calc-host/src/session.rs:485-487`, used by
  `Worksheet.Activate` in `crates/calc-host/src/automation/select.rs:247-270`).
- **Two windows on one workbook have two active cells.** `Workbook.NewWindow` creates a second
  window with its own selection, scroll and zoom per sheet [doc], [ECMA]. Anything that models
  "the selection" as one value per workbook cannot express this. Freeze panes are per window too
  (`pane` sits inside `sheetView`) [ECMA].

### 1.3 Hidden and automated Excel still has windows

`Application.Visible = False` hides the application; workbooks still have windows (each with its own
`Visible`), and the view members keep working [doc]. Recorded: in an owned hidden Excel session
(Excel 16.0.20527), worksheet functions reading `ActiveSheet`, `Selection`, `ActiveCell` and
`ActiveWindow` got the user's sheet and selection (`$B$2:$C$3`, `$B$2`, a `Window`), not the
caller's, and writing to them failed with 1004
(`crates/calc-xll-reference/fixture/vba/active-objects-measured.json`, dc-0f1k.12) [rec]. The Excel
service records the application flags of its hidden sessions per job (`baseline_before`: `Visible`,
`ScreenUpdating`, `EnableEvents`, `Interactive`, `DisplayAlerts`, `StatusBar`, `CutCopyMode`,
`Calculation`, `CalculateBeforeSave`, `AutomationSecurity` and the multi-threaded calculation
settings, e.g.
`crates/calc-engine/tests/fixtures/excel-calc-probes/P14/eng9-20261103/conditions/A4-pure/receipt.json:12-31`)
[rec]. One caveat is recorded: in round ww24 the activation events of a probe did not fire in the
hidden window (`docs/plan/windows-evidence/ww24/report.md:7`); whether that is Excel's rule or the
probe's is [open].

So a headless DNA Calc (the hosting API, `dnacalc`, the xtask harness) needs windows and a selection
as soon as anything reads them, exactly as the desktop does. They are part of the engine's Excel
model, not of the user interface. Section 6 makes them lazy.

### 1.4 Behaviour that depends on view state

- **Events.** `SelectionChange`, `SheetSelectionChange`, `Activate`/`Deactivate`,
  `SheetActivate`/`SheetDeactivate`, `WindowActivate`/`WindowDeactivate`/`WindowResize` are raised
  by view changes [doc]. That a macro's `Select` raises `Worksheet_SelectionChange` is recorded
  (`docs/plan/windows-evidence/ww27/undo.json:7`) [rec]; activation events in a hidden window are
  [open] (1.3).
- **Cancellable UI events.** `BeforeDoubleClick(Cancel)` and `BeforeRightClick(Cancel)` run before
  the default action and can cancel it [doc]. They come from a gesture in a view and must be answered
  synchronously before the view enters edit mode or opens its menu.
- **Commands on the selection.** `xlcFormula` and `xlcClear` without a reference act on the
  selection [doc]; `Selection.Value = ...` in VBA [doc]; Ctrl+Enter in the UI.
- **Worksheet functions.** A VBA function reads the user's `ActiveSheet` and `Selection` [rec, 1.3].
  CUBE functions stay `#GETTING_DATA` while `ScreenUpdating` is off (measured 2026-11-07; only the
  summary is committed, `crates/calc-func/src/cube.rs:6-8`) [rec, summary].
- **Admission.** `Interactive = False` blocks keyboard and mouse input [doc]. `Ready` is documented
  only as True "when the Microsoft Excel application is ready" [doc]; that it is False during cell
  edit mode, calculation, a running macro or a modal dialog is [open]. Whether COM calls are rejected
  during cell edit mode is [open]. Marshaled COM calls during calculation got `RPC_E_CALL_REJECTED`
  (X19 `COM_STA2`, Excel 20527; summary in `docs/architecture/OBJECT_MODEL.md` section 9 and
  `docs/plan/windows-queue.md`, raw readings not committed here) [rec, summary].
- **Undo.** `Application.Undo` "undoes only the last action taken by the user before running the
  macro ... It cannot be used to undo Visual Basic commands" [doc]. Recorded: `Application.Undo`
  called through COM after macro writes failed with an HRESULT, while an `OnUndo` handler registered
  by the macro ran and its writes raised Change (`docs/plan/windows-evidence/ww27/undo.json:7-21`,
  README line "COM Undo declined") [rec]. Whether the list is per application or per workbook, and
  whether an automation write empties it, are [open].
- **Defaults.** `DisplayAlerts` set to False is set back to True when the code finishes, unless the
  code runs cross-process [doc]. `StatusBar` returns False while Excel controls the status bar and
  is restored by assigning False [doc]. Microsoft says to set `ScreenUpdating` back to True when the
  macro ends [doc], which does not say whether Excel does it itself: [open]. The recorded runs in
  `ww27/undo.json` and `ww23/e/observations.jsonl:24-27` read `ScreenUpdating` False after a macro,
  but those sessions start with it False (`baseline_before` above), so they do not settle it.
- **Lifetime.** `UserControl` is True "if the application is visible or if it was created or
  started by the user", and when it is False "Microsoft Excel quits when the last object in the
  session is released" [doc].

### 1.5 What is left as "UI only"

Excel's interfaces expose more of the screen than the draft said: geometry in points
(`Range.Left/Top/Width/Height`, `Window.UsableWidth`, `PointsToScreenPixelsX`, `RangeFromPoint`,
`VisibleRange`), fonts (`Range.Font`, `StandardFont`), the theme (`Workbook.Theme`), key bindings
(`Application.OnKey`), chrome visibility (`DisplayFormulaBar`, `DisplayStatusBar`,
`DisplayFullScreen`) and command bars and ribbons (`CommandBars`, `IRibbonUI`) [doc]. Where Excel
exposes a value, the runtime holds Excel's value and the skin renders it; where the value depends on
a real window (pixels per point, usable size), the viewer reports it to the runtime (5.7) and a
window with no viewer uses a default geometry ([open]: what hidden Excel answers).

What no Excel interface reads or sets, and so stays in the page: hover; focus inside the page's own
controls; the text of a cell draft while it is typed; IME composition; drag and selection previews
before the button is released; animation and sub-cell scroll offsets; panel layout; which DNA Calc
view (Classic, Notebook, Model map, Inspector, App) is on stage; DNA Calc's own theme and keymap.

Two borderline items are shared in part: whether an edit is in progress (the runtime must know an
edit started and ended for admission, while the draft text stays in the page), and the copy marquee
(`CutCopyMode` is application state; its drawing is UI).

---

## 2. Inventory: where the shared state lives today

### 2.1 The crates involved

| Crate | Role today |
|---|---|
| `calc-host` | `HostSession`: the workbook, history, selection, subscriptions, events (`src/session.rs:477-498`); `HostRuntime`: the open workbooks, identities, activation order, the opener's event switch (`src/automation/books.rs:96-176`); `WorkbookAutomation`: the workbook object-model profile (`src/automation.rs:236-278`); `SkinIntent`, `HostDelta`, `SessionCommand`; `c_api_commands.rs` (C API commands onto the object model, called only from tests) |
| `calc-session-types` | neutral types both sides name: grid addresses, print, history entries, `Origin`, the skin-contract `Selection` (`src/target.rs:82-88`) |
| `calc-object-model` | descriptor, `ObjectModel`, `ValuesOnly` profile |
| `calc-host-vba` | VBA projects for DNA Calc: its own `WorkbookAutomation` per project (`src/lib.rs:586-588`); the `Factory` behind `Workbooks.Open` (`src/book.rs:155-221`), which builds an `OwnedBook` (`book.rs:21-25, 209-214`) that the runtime then owns; view verbs (`ViewId`, `ViewRequest` from `calc-skin`, `src/command.rs:337`) |
| `calc-skin` | the skin wire contract: `WorkbookPort`, `Operation`, `Event::Selection`, `Frame` (`src/workbook.rs:1265-1363`) |
| `calc-skin-host` | serves `calc-skin` over one `HostSession` it owns by value (`src/lib.rs:92-118, 404-458`); its own Find (`src/find.rs`) |
| `calc-office-js` | Office.js batch executor (`Executor`, wire, manifest, map), built and tested (`tests/batch.rs`, `tests/manifest.rs`), used by `dnacalc serve` and by the browser page's panes (`calc-skin-host/src/office_panes.rs`) |
| `calc-js-host` | JavaScript custom functions (QuickJS), loaded through `calc-addin-host` (`crates/calc-addin-host/src/host.rs:34`) |
| `calc-formula-kernel`, `calc-formula-host` | level 0 (Formula Explorer): parsing and the stateful formula host (`dna_onecalc::Session` re-exports it) |
| `dna-skin-runtime`, `dna-shell`, `dna-grid`, `dna-view-*`, `dna-kit` | the new page: client state machine, shell, views |
| `apps/dna-calc`, `dna-calc-model`, `dna-calc-protocol`, `dna-calc-worker` | the legacy page, its wire (72 intents, `dna-calc-model/src/projection.rs`) and the worker `Server` (`dna-calc-worker/src/server.rs:480-515`) that owns one `Workbook`, which owns the `HostSession` (`workbook.rs:223-257`) |
| `apps/dna-calc-preview`, `dna-calc-preview-worker` | the new page with all six views installed, Classic first (`dna-calc-preview/src/bin/dna-calc-preview-web.rs:96-101`), and its browser worker (`SkinHost` over a blank session) |
| `apps/dna-ext-sdk` | signed Wasm extensions run in page-side Workers, emitting `Origin::Extension` batches |
| `apps/dna-calc-desktop` | the Windows executable: WebView2, add-ins, COM, the timer |
| `calc-com-host`, `calc-addin-host`, `calc-xll-host` | COM projection (with `CommandBars`, `COMAddIns`, the live ribbon), the add-in set, the XLL C API |

### 2.2 Item by item

"Copies" counts places that hold the value, not places that read it.

| State | Excel scope | Where it lives today | Copies and how they are kept in step |
|---|---|---|---|
| **Open workbooks, ActiveWorkbook** | application | `HostRuntime.books` with `active` and an activation history (`books.rs:78-125`), one entry per `WorkbookAutomation` | The UI has one workbook per page (`Server.book`, `SkinHost` `State.session`). A workbook a macro opens (`Workbooks.Open`) is an `OwnedBook` the runtime owns (`calc-host-vba/src/book.rs:209-214`) and no page shows: it is invisible. `CalculationDomain` (`calc-host/src/domain.rs:103`) is a second registry, used by tests and by the harness (`tools/xtask-harness/src/compare.rs:909`, `linked_workbooks.rs`, `trusted_code.rs`) (dc-9cbv9). |
| **Windows** | application, workbook | No window entity. `ObjectKey::BookWindow(workbook)` is one window per workbook; `Windows.Count` is the number of open books (`automation/window.rs:1-9, 131-139`). No `NewWindow`. | `WindowState` and `Caption` live in `WorkbookAutomation` maps (`automation.rs:264-269`), invisible to any UI and to the other `WorkbookAutomation` instance (2.3). |
| **Active sheet** | window | Derived: the selection's sheet, else the loaded file's active sheet, else the first (`automation/select.rs:84-92`) | Three more copies: the COM projection's sheet name, set by `AddinHost::set_active_sheet` (`calc-addin-host/src/host.rs:475-477`); the XLL host's `state.active_sheet` (`calc-xll-host/src/native.rs:926-932`), set by `bind_sheet` (`host.rs:130`) and by the desktop's `context_changed`, which recomputes the active sheet itself (`apps/dna-calc-desktop/src/automation.rs:145-151`); at save, the legacy page's own `active_sheet`. |
| **Selection, ActiveCell** | window × sheet | `HostSession.selection: calc_value::Selection` (active cell and areas, `calc-value/src/grid.rs:274-280`; `session.rs:484`) | (1) `calc-skin-host` `State.selection` with `selection_seq`, `object_selection` and `selection_cause` (`calc-skin-host/src/lib.rs:96-100`), refreshed by comparing with the session after each call it routes (`with_session`, `lib.rs:543-555`; macros, `macros.rs:198-202`). (2) The new page's confirmed and optimistic (`shown_selection`) copies (`dna-skin-runtime/src/workbook.rs:11-12`), reconciled by `ClientEcho { client_seq }` versus `Macro`/`History` causes. (3) `WorkbookAutomation`'s `snapshot` (`automation.rs:244`), refreshed by `context_changed` on object-model access. (4) The evaluator's `UserView`: one sheet and one cell, "a larger one is not modelled" (`calc-func/src/udf.rs:414-427`), so the recorded `$B$2:$C$3` answer cannot be given. (5) The legacy page's grid selection, read back from each intent's `Outcome.selection` (`dna-calc-model/src/projection.rs:1579-1580`); the legacy wire has no selection event (`projection.rs:2205-2243`), and a command made against a stale selection is refused (`dna-calc-worker/src/server.rs:793`). |
| **Selection of objects** (shapes, charts, form controls) | window | only `calc-skin-host` `object_selection: Option<SourceRef>` (`lib.rs:99`), which can hold several objects (`SourceRef::Objects`, `calc-session-types/src/target.rs:35`) | `Application.Selection` returns the cell range while the user has an embedded chart or shape selected (`automation.rs:1152-1158`), where Excel returns the object [doc]; with a chart sheet active it returns `Nothing` (`automation.rs:1145-1150`, from ww24). Chart-element selection (`Series`, `Axis`) has no model. |
| **Selection type** | window | `calc_value::Selection` (no sequence, no group, no item) in the session; `calc_session_types::Selection` (sequence, `SourceRef`, group, presentation item) on the wire | Two types; `calc-skin-host` converts (`lib.rs:146-160`). Sheet groups are refused on both routes (`Worksheet.Select Replace:=False`, `select.rs:271-287`; `grouped`, `calc-skin-host/src/lib.rs:715-720`). |
| **Per-sheet remembered selection** | window × sheet | `HostSession.sheet_selections` (`session.rs:487`) | One copy; one window implied. |
| **Merged-cell expansion of a selection** | window | the legacy worker expands a click into merged areas (`dna-calc-worker/src/server.rs:3770-3807`) | Not applied on the object-model route or the new skin route. Excel's rule for `Range.Select` inside a merge is [open]. |
| **Scroll position** | window × sheet | object model: `HostState.sheet_view_overrides[sheet].top_left` (`automation/window.rs:409-430`), seeded from the file | The new page scrolls in the DOM (`apps/dna-grid`) and never reports it; skin decision 14 keeps scroll in local storage (SKIN_ARCHITECTURE section 2, row 14). The legacy page sends its pane scroll at save (`SaveWindow`, `projection.rs:1589-1620`). `Application.Goto(..., Scroll)` is "read and ignored" (`select.rs:294-297`). Three unconnected copies. |
| **Zoom** | window × sheet | `sheet_view_overrides[sheet].zoom` via `set_sheet_zoom` (bumps the view revision, `state.rs:1364-1373`) | Shared: the skin's `StepWorksheetZoom` (`calc-skin-host/src/lib.rs:1097-1102`) and `Window.Zoom` (`window.rs:396-405`) write the same field; the skin reads it back in `Geometry` (`calc-skin-host/src/query.rs:1666`). The legacy page sends its own zoom at save. |
| **Freeze panes, split** | window × sheet | the authored model: `ModelRoot` holds one pane layout per sheet (`calc-doc-model/src/definitions.rs:755-777`), changed by `WorkbookCommand::FreezePanes`, an undoable edit (`window.rs:509-543`) | Shared by both routes, but per sheet, so two windows cannot differ, and recorded as a model change and undo step, while Excel files it in the per-window `sheetView` [ECMA]. Whether freezing is undoable in Excel is [open]. |
| **Display flags** | window × sheet / window | worksheet flags in `sheet_view_overrides`; gridlines and formulas through `set_sheet_grid_lines`/`set_sheet_formulas` (shared with the skin's toggles, `session.rs:529-549`); headings, zeros, outline written straight into the overrides without a view-revision bump (`window.rs:477-488`); window-level flags in `WorkbookAutomation.window_views` | `window_views` is keyed by `(workbook, sheet)` (`automation.rs:265`, `window.rs:499`), so `DisplayWorkbookTabs` and the scrollbar flags, which are per window, are stored per sheet. Invisible to the UI. |
| **Sheet view mode** | window × sheet | only the legacy page, sent at save (`sheet_view_modes`, `server.rs:4236-4252`) | No object-model member (`Window.View`) yet. |
| **ScreenUpdating** | application | `WorkbookAutomation.screen_updating` (`automation.rs:246`) and `HostSession.screen_updating` (`session.rs:497`) | The member writes both (`application.rs:748-762`); `context_changed` copies the automation's value into the session (`automation.rs:679-683`). `calc-skin-host` withholds frames while it is off, lets exactly one frame through after a macro ends (`macro_ended`, `lib.rs:1201-1204`, `macros.rs:192`) and then withholds again for as long as it stays off, inside a macro or not; the legacy worker ignores it. Per workbook, not per application. |
| **StatusBar** | application | `WorkbookAutomation.status_bar` (`automation.rs:252`) | `xlcMessage` goes through `calc_xll_host::StatusSink`, which the composition root implements as `AppCommand::SetStatusBar` (dc-58e8s); the XLL host keeps no copy. SKIN_ARCHITECTURE section 13 says `Application.StatusBar` shares the session's live state; the code does not. |
| **DisplayAlerts** | application | `WorkbookAutomation.display_alerts` (`automation.rs:250`) | No UI reads it; it is not reset at the end of a run. |
| **EnableEvents** | application | per session: `workbook_events_switch()`; `HostRuntime.opener_events` for a workbook a macro opens (`books.rs:105-107`) | `RECALC_CONTRACT.md` notes the switch belongs to the session rather than the application. The desktop shares the session's switch with the COM `ApplicationHost` (`OBJECT_MODEL.md` section 11). |
| **Interactive, edit mode** | application | not modelled (`Interactive` refuses, `calc-host/tests/automation.rs:17873`) | The page's `InputMode` (`Ready`/`Enter`/`Edit`/`Point`, `dna-skin-runtime/src/commands.rs:45-54`) is never told to the host. |
| **CutCopyMode, the marked copy** | application | object model: `WorkbookAutomation.clipboard` (`automation.rs:261`, `application.rs:778-815`) | The skin's copy is a separate `Local.copied` per connection (`calc-skin-host/src/lib.rs:569-571`), copy only, no cut; the legacy worker keeps a third (`server.rs:501-502`, snapshots and `next_clip`). A user's Ctrl+C is not `CutCopyMode` to a macro, and a macro's `Range.Copy` is not on the page. |
| **Find settings** | application [doc] | `WorkbookAutomation.find` (`automation.rs:259`) | The skin's Find (`calc-skin-host/src/find.rs`) keeps no shared settings; the UI dialog and `Range.Find` do not share them as Excel documents. |
| **Calculation mode, CalculationState, CalculateBeforeSave** | application | `HostState` per session (`SessionCommand::SetCalcMode`; `calculate_before_save`, `session.rs:1082`) | Per workbook. |
| **MultiThreadedCalculation** | application | `WorkbookAutomation.multithreaded` (`automation.rs:248`) | Per object-model instance. |
| **DefaultFilePath, current directory** | application | `WorkbookAutomation.default_file_path` (`automation.rs:254`), `HostState.default_file_path` (`state.rs:219`), and the VBA file session's current directories (`calc-vba/src/files.rs`) | Three copies. |
| **Sheet protection set by a macro** | sheet | `WorkbookAutomation.sheet_protect` (`automation.rs:271`), including `UserInterfaceOnly`; a save-only copy in `HostState.sheet_protection_saves` (`state.rs:223-224`) | Neither is read by the skin's edit admission, so a sheet a macro protects is still editable on the page. |
| **AdvancedFilter in place** | sheet | `WorkbookAutomation.in_place` (`automation.rs:274`): the rows it hid | Invisible to the UI and to the other `WorkbookAutomation`. |
| **Undo history** | application [open] | `HostSession.history` per session; each step stores one selection before and after, with no window (`calc-host/src/history.rs:163-172`) | Automation writes through `execute` become ordinary undo steps. Macro runs are grouped into one irreversible entry only on the new skin route (`calc-skin-host/src/macros.rs:185`); the legacy route records each VBA write as its own step (`dna-calc-worker/src/workbook.rs:566-568`). No `Application.Undo` or `OnUndo`. |
| **Dialogs** (MsgBox, InputBox, file pickers) | application | VBA: answers supplied in advance through a scoped thread-local (`calc-vba/src/dialog.rs:42`); `VbaAutomationHost` reads them for `GetOpenFilename`/`GetSaveAsFilename` (`calc-host-vba/src/lib.rs:122-152`). The legacy browser page registers pre-picked files there (`apps/dna-calc-worker/src/server.rs:1381-1437`). The desktop's own file dialogs call `calc_platform_desktop::dialogs::open_file` (`app.rs:492, 567`); its COM `AutomationHost` answers the pickers with `NotAvailableHere` (the defaults, `calc-host/src/automation.rs:77-102`) | No route from a running macro to the new page's UI and back. |
| **Command bars and ribbons** | application | `calc-com-host` `CommandBars`, `COMAddIns` and the live ribbon (`src/office.rs`, `src/office/ribbon.rs`) | The desktop polls the ribbon on every tick (`app.rs:799, 855-856`) and pushes it over a private `ribbon:` WebView2 message (`app.rs:392-397`), outside both page wires. VBA does not see the COM-only `CommandBars`. |
| **Office.js handles** | caller | `calc-office-js` `Executor` handle table (`src/exec.rs`) | Not wired to any session today. |
| **DNA Calc views and panels** | (not Excel) | page state; view documents in the view part (`urn:dnacalc:views:v1`); macro view verbs emit `ViewRequest` (`calc-skin/src/macros.rs`) | `calc-host-vba` depends on `calc-skin` only for `ViewId` and `ViewRequest` (`command.rs:337`). |

### 2.3 Two object models for one workbook

In the desktop's legacy app mode there are two `WorkbookAutomation` instances for one open
workbook: the one the desktop binds into the COM projection
(`apps/dna-calc-desktop/src/automation.rs:188-189`, reaching the session through the page's
`Server`, `automation.rs:13-16`) and the one `calc-host-vba` builds for the workbook's VBA project
(`crates/calc-host-vba/src/lib.rs:586-588`). Each holds its own copy of every field in
`automation.rs:236-278`: `snapshot`, `screen_updating`, `multithreaded`, `display_alerts`,
`status_bar`, `default_file_path`, the `Range` leases (`ranges`), `find`, `clipboard`, `last_goto`,
`window_views`, `window_captions`, `window_states`, `sheet_protect`, `in_place`, `style_handles`.
A macro that sets `Application.StatusBar` and a COM client that reads it talk to different objects.
Only the VBA one registers with the `HostRuntime` (`calc-host-vba/src/lib.rs:589`). The VBA one's
`AutomationHost` cannot reach the session outside an event or invocation at all
(`calc-host-vba/src/lib.rs:160-169`). `Application.ThisWorkbook` is answered from the instance's own
workbook (`current_book`, `automation.rs:326-331`).

### 2.4 Two traces

**A macro or COM client calls `Range("B2").Select`.** `WorkbookAutomation::range_select`
(`select.rs:161-180`) checks the sheet is active, then calls
`session.dispatch_from(CommandIngress::Automation, SkinIntent::Select(..))` (`select.rs:94-108`).
`Select` is the one intent dc-oav0c left on `dispatch_from`, but it has seven call sites, because
model commands select as a side effect: `select.rs:101`, `structure.rs:291, 423, 512`
(adding, moving and deleting sheets), `sheet_copy.rs:247, 548`, `chart_sheets.rs:192`. The session
moves its selection (`session.rs:2780-2806`), notifies `context_changed`, updates `user_view`, resets
selection interests, and raises `SheetDeactivate`/`SheetActivate` on a sheet switch or
`SelectionChange` otherwise (`session.rs:2726-2777`). How it reaches a UI depends on the route:

- legacy page: not pushed. The page learns it from the next intent's `Outcome.selection`, and a
  command it made before that is refused as stale (`server.rs:793`);
- new page inside `SkinHost::with_session` or a skin `RunMacro`: `update_selection(cause)` gives a
  new sequence and the next frame carries `Event::Selection { cause: Macro }`
  (`calc-skin-host/src/lib.rs:138-144, 551-553`; `macros.rs:198-202`);
- new page with a COM client on the desktop: not reached at all, because the COM object model is
  bound to the legacy `Server`'s session, not to the `SkinHost`'s (section 4.1).

**A user clicks C5.** New page: `dna-grid` gesture; `Client::select` updates `shown_selection` at
once through `FrameStore::select` and sends `WorkbookRequest::Select { selection, client_seq }`
(`dna-skin-runtime/src/client.rs:680-698`, `workbook.rs:35-40`); `calc-skin-host::Connection::select`
(`lib.rs:714-735`) dispatches `SkinIntent::Select` with `CommandIngress::UserInterface`; the session
raises `Worksheet_SelectionChange` through the VBA event owner (`calc-host-vba/src/lib.rs:737-772`)
and the COM observer (`automation.rs:1650-1662`) if either is attached; the echo returns as
`Event::Selection { cause: ClientEcho }`. A VBA handler that reads `ActiveCell` gets it through
`WorkbookAutomation::with_access` -> `context_changed` -> the snapshot (`automation.rs:737-770,
1183-1191`). On the new page in the desktop today no VBA owner or COM observer is attached to the
skin's session (`app.rs:327-356`), so no event fires.

### 2.5 Statements in the existing documents that the code does not bear out

- SKIN_ARCHITECTURE section 0 item 3 and section 4.2: "Selection ... live in `HostSession` (the same
  `Selection` and `ActiveCell` that VBA and COM see)". True for one session; on the desktop the skin
  and COM have different sessions (section 4.1). Amended with this revision.
- SKIN_ARCHITECTURE section 13: `ActiveWindow` and `Application.StatusBar` "share the session's live
  state". `StatusBar` is in `WorkbookAutomation` (and a second copy in the XLL host);
  `ActiveWindow` is a constant per workbook. Amended.
- HOSTING_API section 3: "Skin layer (SkinIntent, HostDelta: UI only)", and "calc-host depends on
  calc-skin", "`advance_observed` is crate-private", the `BOOKS`/`OPENER_EVENTS` thread-locals and
  automation committing through `SkinIntent`: the first is wrong (the selection feeds `user_view`,
  events and the object model), the others were made stale by `a65002cdc`, `56f81ef90`, `4a176abd2`
  and `3b47ea41e`. Section 3 is replaced with this revision.
- `crates/calc-host/src/session_command.rs:3-7`: `Select`, `SetInterest`, `EnterSelection` and
  `RestoreMacroCheckpoint` are "the skin's". Only `SetInterest` (a subscription) is; the others are
  an object-model operation, a command on the selection and a history operation.
- API_FACES 5.2 builds the Office.js batch on the legacy `dna-calc-protocol` and `Server`, which
  SKIN_ARCHITECTURE M3 deletes; ADDIN_SURROGATE section 2 names the legacy `WorkbookTransport` as the
  seam that crosses. Both amended.

---

## 3. Command routes

### 3.1 The routes

| Route | Vocabulary | Translator | Enters the session as | Ingress recorded |
|---|---|---|---|---|
| Legacy page | `dna-calc-model` `Request`/`Intent` (72 intents) | `dna-calc-worker/src/server.rs` (the intent match is about 1,160 lines, `server.rs:2612-3769`) | `SkinIntent` via `dispatch` | `UserInterface` |
| New page | `calc-skin` `Batch`, `Operation`, `select`, `navigate` | `calc-skin-host` (`lib.rs`, `batch.rs`, `proposal.rs`, `macros.rs`) | `dispatch_skin_edit` and `dispatch_skin_paste` (`lib.rs:949-951`), `SkinIntent`, `dispatch_skin_group`, `with_macro_history` (`macros.rs:185`), `record_trail` (`lib.rs:1175`), direct setters (`toggle_formulas`, `toggle_gridlines`, `step_worksheet_zoom`, `lib.rs:1089-1102`) | `UserInterface`, for every connection origin (below) |
| Object model (COM, VBA, in-process Rust) | `ObjectModel::invoke(target, Call)` | `WorkbookAutomation` handlers | `execute(SessionCommand)`; `Select` via `dispatch_from`; some members write session state directly (3.3) | `Automation` |
| C API commands | `xlc*` ordinals | `crates/calc-host/src/c_api_commands.rs`, onto object-model members (`Range.Select`, `Selection`, `ActiveCell`, `ScreenUpdating`, `StatusBar`) | via the object model | `Automation`; but nothing calls it outside tests: `calc-xll-host` does not reach it |
| Office.js | batches | `calc-office-js` `Executor`, through `calc-skin-host::OfficeConnection` | via the object model | `Automation` |
| Hosting API | not built (HOSTING_API) | `calc-hosting` | `SessionCommand` via `execute` | `Automation` |
| VBA `Application.Run`, workbook events | CalcVBA calling the object model | `calc-host-vba` | via the object model, with the session lent (`with_event_session`) | `Automation` |
| Host inputs | async completions, RTD values, user-function tables, the clock | the desktop and the skin host | `SkinHost::with_session(SelectionCause::Open, ..)` (`apps/dna-calc-desktop/src/app.rs:692, 753, 865`; `calc-skin-host/src/lib.rs:543-555`) or direct session methods (`update_rtd`, `lib.rs:535`) | none: not logged |

**One commit point for authored changes.** Authored changes that go through
`HostSession::dispatch_with_history` (`session.rs:1337` onward) are numbered, linked to the running
command (`active_command`, so a handler's writes are children), committed through `dispatch_slice`,
recorded in history, delivered as deltas and followed by events. `execute` and `dispatch` differ only
in the ingress they record (`session.rs:1295-1309`). Not everything goes through it: `record_trail`
commits a view-part edit with `dispatch_slice` directly, with no log record and no history
(`session.rs:2303-2313`); the view setters of 3.3 and the host inputs above bypass it too.

**What differs by ingress** is the order of Change and automatic calculation: a user-interface
write raises Change after commit and before calculation (a DNA Calc policy pending UI recordings);
an automation write calculates synchronously to the end and then raises Change, because recorded
COM traces show that order (P22, Excel 20527) (`session.rs:2407-2456`;
`docs/architecture/RECALC_CONTRACT.md`, paragraph on UI ingress) [rec]. Ingress is a real property
of a command. Today it is wrong for some callers: `dispatch_skin_edit` and `dispatch_skin_paste`
hard-code `CommandIngress::UserInterface` (`session.rs:1311-1336`), and `calc-skin-host` uses them for
every connection, so an agent's or an extension's batch raises Change in UI order.

### 3.2 Effects of one command, in order

For an authored write through `dispatch_with_history`:

1. sequence number and parent assigned (`session.rs:1343-1352`);
2. commit (`dispatch_slice`), reference tracker updated, deltas delivered to subscriptions
   (`DeltaCause::Committed`);
3. history step recorded with selection before and after (`session.rs:2280-2285, 2323-2354`);
4. user-interface ingress: Change events (sheet, then workbook) through the VBA owner and observers;
5. automatic calculation unless Manual (synchronous to the end for automation ingress), deltas for
   each publication; `Calculate` events collect sheets across publications and fire once the
   calculation completes, `AfterCalculate` to observers only (`events.rs:553-616`);
6. automation ingress: Change events, or a recorded refusal if calculation did not finish
   (`session.rs:2451-2456`);
7. the log record is pushed last (`session.rs:1585-1593`), so a handler's child records precede
   their parent in the log;
8. the skin host then records the touch, and the next frame carries updates and events, unless
   `ScreenUpdating` is off (`calc-skin-host/src/lib.rs:1198-1210`).

For a selection change: state moved, `context_changed`, selection interests reset, then
Activate/Deactivate or SelectionChange (`session.rs:2726-2806`). Selection changes are logged but are
not undo steps; undo restores the selection of the step it undoes.

Event handlers run inside the command with the session lent to them (`automation.rs:134-165,
540-565`). A handler that writes or selects starts a nested command (a child record); a handler that
selects inside `SelectionChange` raises a nested `SelectionChange`, guarded only by `EnableEvents`.
What Excel does there (whether, and how deep) is [open].

### 3.3 Side doors

State that changes without a log record, a receipt or an undo step:

- **View setters.** `Window.Zoom` (`window.rs:396-405`), `ScrollRow`/`ScrollColumn`
  (`window.rs:409-430`, no view-revision bump), the worksheet display flags (`window.rs:466-488`),
  `ScreenUpdating` (`application.rs:748-762`); the skin's formula, gridline and zoom toggles call the
  same setters (`calc-skin-host/src/lib.rs:1089-1102`).
- **Host inputs.** RTD updates, async and native returns, user-function tables and the clock reach
  the session through `with_session(SelectionCause::Open, ..)` or direct methods (3.1). None is
  logged, so `replay` (`session.rs:376-439`) cannot reproduce an RTD- or async-driven run, and the
  cause label `Open` is wrong for all of them.
- **Agent navigation.** `Connection::navigate` on an `Origin::Agent` connection moves the shared
  selection (`calc-skin-host/src/lib.rs:737-787`, cause `SelectionCause::Agent`): an agent moves the
  person's cursor.
- **The view-part trail** (`record_trail`, 3.1).

View changes need their own command group with receipts, and host inputs need a logged group of
their own (section 5.5).

### 3.4 Where the recent and held work stands

| Bead | Landed or proposed | Assessment |
|---|---|---|
| dc-nm4hb (closed) | `HostRuntime` owns open workbooks and identities (`4a176abd2`); `SessionCommand` and `execute` (`cd83fb822`); public `advance`, `random_seed`, `set_random_seed` (`56f81ef90`); `calc-session-types`, `calc-host` without `calc-skin` (`a65002cdc`) | Stands. The runtime is the right owner for the book registry and grows to own windows and application state (section 5). |
| dc-oav0c (closed) | automation commits through `execute(SessionCommand)` (`3b47ea41e`) | Stands for writes. `Select` stayed on `dispatch_from(SkinIntent)`: the symptom of the missing view command group. |
| dc-jq042 (held) | move the remaining UI-ingress `dispatch(SkinIntent)` callers to `SessionCommand`, then move `SkinIntent` to `calc-skin-host` | Changed: `SessionCommand` is a façade that converts into `SkinIntent`, and the log stores `SkinIntent` (`session_command.rs:86-112`, `session.rs:344`), so the dependency points the wrong way. The log's type changes first, `SkinIntent` is then deleted rather than moved (5.5). Scheduled after the construction milestone (8.2). |
| dc-9cbv9 (held) | one book registry (`CalculationDomain` and the VBA `Factory`/`Books`) | Needed, and wider: the runtime's list of workbooks and windows; ownership rule in 5.8. |
| dc-87f1t | replace scoped thread-locals (`FILES`, `EVENT_SESSION`, `ACTIVE`) | These three are replaced: the lent sessions are frames of `HostRuntime`'s `CallStack` (`calc-host/src/runtime/call_stack.rs`), and the mounted files and the capability policy are a `calc_vba::LoadContext` that `Placement` and `ApplicationOptions` carry and the loaded project keeps. Still thread-locals, for the call stack of 5.8: `RUN_DEPTH` (`calc-vba/src/events/source.rs:52-53`, `calc-host-vba/src/command.rs:296-297`), `EVENT_SCOPE` (`source.rs:37`), `OBJECT_DENIALS` (`source.rs:46-49`), the XLL `FRAME` (`calc-xll-host/src/callbacks.rs:99`), `OPENING` and `DEFAULT_RUNTIME` (`books.rs:178-182`), `SESSION_MODELS` (`calc-vba/src/projection.rs:45-46`), the dialog `ACTIVE` (`calc-vba/src/dialog.rs:42`), and the worker's `NATIVE_CLOCK` and `SERVER` (`apps/dna-calc-worker/src/workbook.rs:108`, `worker.rs:248-249`). |

---

## 4. Construction

### 4.1 `dna-calc-desktop` (app mode) today

In the order the code runs:

1. `calc_addin_host::prepare_process()` before anything else (`main.rs:289`); then `app::run`
   parses options (`app.rs:941` onward).
2. `Shell::new("DNA Calc")`: the XLMAIN/XLDESK/EXCEL7 window chain (`app.rs:967`), shown at once
   (`app.rs:969`); `--hidden` is parsed and then discarded (`app.rs:1154`).
3. `WebView::create` (`app.rs:979-985`).
4. A provisional legacy `Server::new()` (`app.rs:1002`), with a blank workbook, in an
   `Rc<RefCell<Server>>`.
5. `AddinHost::new(&shell, ..)` (`app.rs:1031`): XLL host and a COM projection bound to `ValuesOnly`.
6. `bind_automation(&set, &server)` (`app.rs:31-48, 1039`): a `WorkbookAutomation` over
   `SessionAccess::Server(weak server)` (`automation.rs:13-16, 188`), bound into the projection.
7. Page assets served and navigated (`app.rs:1149-1153`), `ThreadTimer` at 8 ms (`app.rs:1155`,
   `TICK_MS` at `app.rs:157`); its `tick` drives the ribbon, calculation, RTD and native returns
   (`app.rs:855-930`).
8. When the legacy page says `hello`, **a new `Server` replaces the provisional one**
   (`app.rs:419-452`). Only then is out-of-process COM published (`app.rs:437-447`).
9. When the new page says `hello:skin-v1`, `open_skin_primary` opens **another** `HostSession`
   (`app.rs:327-356, 398-417`) with fetch, import, RTD and user functions, but no
   `WorkbookAutomation`, no event observer and no macro policy.
10. Extra page channels (`@channel`) each get their own legacy `Server` or blank `WireSession`
    (`app.rs:275, 366-391`; `carrier.rs:66`), and the COM ribbon runs over its own `ribbon:`
    message (`app.rs:392-397`).

So the page owns the session: a page reload replaces the workbook, COM is published only after a
page exists, and the new page's session is invisible to COM.

### 4.2 `dna-calc-desktop --engine`

`main.rs:182-272`: shell (`:182`), `AddinHost::new` (`:191-198`), macro policy, `engine::open`
(`:208-215`, session first, "as in Excel"), the session in `Rc<RefCell<HostSession>>`,
`bind_automation(SessionAccess::Session)`, sheets bound to the XLL host, add-ins loaded
(`:226-230`), cases run (`:261-272`). The closest existing thing to the target: session first, object
model bound to it, UI absent.

### 4.3 The browser

- Legacy: the page starts a Web Worker; `worker.rs::make_worker_server` builds a `Server`
  (`dna-calc-worker/src/worker.rs:65-70`), which builds a blank `Workbook` (`server.rs:473-503`).
  VBA, when enabled, prepares the project with its own `WorkbookAutomation`
  (`workbook.rs:672-682`) and installs `calc-host-vba`'s application (`workbook.rs:695-707`).
- New preview: the page starts a dedicated module Worker (`dna-calc-preview-web.rs:23-29`);
  `dna-calc-preview-worker` opens a blank session, wraps it in a `SkinHost`, connects one
  `Origin::User { view: "classic" }` connection (`dna-calc-preview-worker-web.rs:89-110`), runs
  calculation slices on `setTimeout(0)` (`advance`, `:36-54`) and a 50 ms model clock (`:56-83`). A
  page reload ends the Worker and its session; the page's journal store (`recovery_store.rs`,
  local storage and the origin private file system) is what survives.

### 4.4 DNA Calc - Formula Explorer

`dna-onecalc-desktop` (`main.rs:133-152`, `app.rs:948` onward): shell, `dna_onecalc::Session` (the
`calc-formula-host` session), `AddinHost::with_profile(.., ValuesOnly)`; `--xll` and `--rtd`
harnesses; with `--transport surrogate` the session and its add-ins run in a second process
(`app.rs:70-73, 642-664`; ADDIN_SURROGATE Stage 3). Level 0 has no `calc-host` and no workbook; its
`ActiveSheet` and `Selection` answers come from its own scratch view (dc-0f1k.12).

### 4.5 `dnacalc` CLI and `dnacalc serve`

- CLI: `apps/dnacalc/src/session.rs:32-147`: `HostSession::open` with calc mode, locale, clock,
  formula policy, file location, directories, mounts (non-Windows) and the file's VBA project.
- `serve`: one thread per WebSocket connection (`serve.rs:133-143`), each with its own legacy
  `Server` or skin `WireSession` over a blank session (`serve.rs:372-410`). Two tabs cannot share a
  runtime, because a runtime is `!Send` and lives on one thread.

### 4.6 The xtask harness

Thirteen harness files open sessions or domains by hand (`compare.rs`, `compare_inventory.rs`,
`compare_minimize.rs`, `compare_triage.rs`, `scenario.rs`, `bench.rs`, `fidelity.rs`,
`classify.rs`, `capture.rs`, `cell_context.rs`, `app_cast.rs`, `trusted_code.rs`,
`linked_workbooks.rs`); `CalculationDomain` is used in `compare.rs:909`, `linked_workbooks.rs` and
`trusted_code.rs`.

### 4.7 Out-of-process COM (API_FACES 3.3, rule of 2026-12-01)

`--automation` or `-Embedding` puts the desktop into app mode (`main.rs:76-82`) and publishes
`LocalAutomation` (ROT and class factory) after the first page `hello` (`app.rs:439-447`). There is
no window-less start. `LocalAutomation` registers one workbook moniker at a time
(`calc-com-host/src/automation.rs:78-83`), and `LockServer` does nothing ("the visible desktop's
lifetime is controlled by the window", `automation.rs:44-47`).

### 4.8 What is wrong with this order

1. The session is created by, and lives inside, the UI's worker object. The object model, COM and
   the add-ins reach it through the page's `Server` (`SessionAccess::Server`).
2. Two UIs (legacy and new) on one desktop process have two sessions; only one has an object model.
3. Two `WorkbookAutomation` instances per workbook, each with application state (2.3).
4. A macro's `Workbooks.Open` creates a workbook no UI can show.
5. Every composition opens a blank Book1 before anything asks for one (`app.rs:1002`,
   `dna-calc-preview-worker-web.rs:89-101`, `WireSession::open_blank`,
   `calc-skin-host/src/wire_session.rs:45`). Excel started by automation may have no workbook at all
   ([open], section 9).
6. The composition is repeated in at least seven places (desktop app, desktop engine, browser
   worker, preview worker, CLI, serve, harness), each wiring routes, clock, user functions, policy
   and events by hand.

### 4.9 Target construction

One composition root per executable, in this order. Names are provisional.

1. **Configuration.** `HostConfig` from arguments and settings: macro level, OS persona, mounts,
   clock, locale, seed, class table, add-in list, whether the process may show a window, the viewer
   to use (section 6) (HOSTING_API M2).
2. **Runtime.** `HostRuntime::new(config)`: the application. It owns the workbooks (sessions), the
   window table (created on first use, section 6), the application state of 1.2, the policy and
   audit sink, the user-function layers, the clipboard mark, the call stack, the one command entry
   and the change feed (section 5). Zero workbooks and zero windows is a valid state.
3. **Injected services.** The composition root gives the runtime what `calc-host` may not name:
   the project loader and macro runner from `calc-host-vba` (as `BookFactory` is injected today,
   `books.rs:135-137`), the dialog service, the add-in host's callbacks, the UI host of section 6.
4. **Native faces** (desktop only): shell, `AddinHost` given the runtime's object model through
   `Rc<dyn ObjectModel>` and a callback trait, never `HostRuntime` itself
   (`tools/xtask/architecture.json` forbids `calc-addin-host` from reaching `calc-host`, rule at
   lines 555-567); `LocalAutomation` published at once, not after a page.
5. **Workbooks.** `runtime.open(bytes, origin)` or `runtime.add()`: a session per workbook, the VBA
   project under the policy, `Workbook_Open`. The file's stored views are kept with the session as
   document data and seed windows when the window table exists. A workbook a macro opens goes through
   the same call.
6. **Skin serving**, only when there is a UI: `SkinHost::new(runtime)`; each page connection is
   runtime-scoped and attaches to windows (5.7).
7. **Owner loop.** One owner thread runs the message pump (desktop STA), `setTimeout` (browser) or
   the caller's calls (hosting API), and calls `runtime.advance(budget)`. Other threads (RTD
   `UpdateNotify`, `xlAsyncReturn`, fetches, a viewer's pipe) reach it only through a `Send` wake
   handle that queues a host input.

### 4.10 What a skin receives and may call

The page gets a `calc-skin` connection and nothing else (SKIN_ARCHITECTURE section 20 item 7). On
the host side `calc-skin-host` receives `Rc<HostRuntime>`, never a `HostSession`. A connection may:

- run runtime commands as `Actor { origin: User { view }, window }` (ingress follows from origin,
  5.5);
- prepare and commit batches through the runtime's `prepare`/`commit` (5.5);
- read through queries and subscribe to the change feed (cells, geometry, windows, application
  status, history, events, dialog requests);
- report facts the runtime needs: edit mode started and ended, with a lease (5.8); the settled scroll
  position and the visible extent and pixel size of each window it shows (5.7);
- answer synchronous requests the runtime makes of a view: cancellable UI events, dialog requests.

It may not hold a second copy of shared state except as a sequence-checked cache (the optimistic
selection and the optimistic scroll position are two), call the object model, or reach a session
around the runtime.

---

## 5. The layering, decided

### 5.1 The principle

Seam 1 is "no user interface and no view state". Excel's object model is the reference for what is
view state (section 1); all of it moves into the runtime, once, and every face translates onto it.
The skin keeps only the state of 1.5.

### 5.2 Layers

```text
 UI           DNA Calc pages (desktop WebView2, viewer process, browser, dnacalc serve):
              dna-shell, dna-view-*, dna-grid, dna-kit, dna-skin-runtime::Client
              UI-only state (1.5) and sequence-checked caches
                     | calc-skin wire (Worker, WebView2, WebSocket, pipe, in-process, surrogate)
 faces        calc-skin-host   object-model faces                   hosting face
 (translate)  (skin face)      COM | C API xlc | Office.js | VBA     calc-hosting (+ C ABI,
                    |                       |                         Python, .NET)
                    |          tier 1 (on demand): ExcelObjectModel,  |
                    |          one per runtime, scoped per caller     |
                    |                       |                         |
 seam 2       HostRuntime (the application): workbooks, application state, policy, user
              functions, clipboard mark, call stack, ONE command entry execute(Actor, Command),
              prepare/commit, ONE change feed, event fan-out
              tier 2 (on demand): the window table (windows, window x sheet view records)
 seam 1       HostSession per workbook: authored model, calculation, history, events, bulk I/O,
              the file's stored views as document data; no UI, no live view state
 engine       calc-engine, calc-doc-model, calc-fml, calc-func, calc-doc, CalcVBA
```

Tier 3, a visible skin, is the top row attached on demand (section 6).

```mermaid
flowchart TD
    subgraph UI["UI (UI-only state); tier 3 on demand"]
        PAGE["DNA Calc pages and viewer: shell, views, grid, Client"]
    end
    subgraph Callers["Code written for Excel / embedders"]
        XL["VBA, COM clients, XLLs, Office.js add-ins"]
        EMB["Rust, C, Python, .NET embedders"]
    end
    subgraph Faces["Faces: translate only"]
        SKIN["calc-skin-host (skin face)"]
        OMF["COM / C API xlc / Office.js / VBA projection"]
        HOST["calc-hosting + bindings"]
    end
    OM["Tier 1: ExcelObjectModel (one per runtime) + per-caller scope"]
    subgraph RT["Seam 2: HostRuntime (the application)"]
        CMD["execute(Actor, Command), prepare/commit, change feed, call stack"]
        WIN["Tier 2: window table: windows, selection, scroll, zoom, panes, flags"]
        APP["Application state: ScreenUpdating, EnableEvents, StatusBar, Interactive, CutCopyMode, Calculation, Find"]
        REG["Workbooks, policy, user functions, audit"]
    end
    SES["Seam 1: HostSession per workbook (no UI, no live view state)"]
    ENG["Engine"]
    PAGE -- "calc-skin wire" --> SKIN
    XL --> OMF
    EMB --> HOST
    OMF --> OM
    HOST -. "on demand" .-> OM
    HOST --> CMD
    SKIN --> CMD
    OM --> CMD
    CMD --> WIN
    CMD --> APP
    CMD --> REG
    CMD --> SES
    SES --> ENG
```

The skin talks to the runtime through the same entry as the object model; there is no line from the
skin to seam 1.

### 5.3 Where view state lives: the window table (decided)

All window state lives in one window table owned by `HostRuntime`, created on first use (section 6).
The session keeps no live view state.

| State | Owner | Notes |
|---|---|---|
| Window order, `ActiveWindow`, `ActiveWorkbook` | runtime | the order is application state |
| Window identity | runtime | `WindowId = (WorkbookId, window number)`; numbers count per workbook, as `Window.WindowNumber` and captions such as `Book1:2` do [doc] |
| Window: workbook, active sheet, `Visible`, caption, position and size, state, window-level display flags, tab ratio | window record | `Window.Visible` separate from `Application.Visible`; real geometry comes from a viewer when one shows the window (5.7) |
| Window × sheet: group membership, selection (cell areas, active cell, active pane, or selected objects and chart element), scroll top-left per pane, zoom, freeze and split, display flags, gridline colour, view mode | window record, keyed by `SheetId` | replaces `HostSession.selection`, `sheet_selections`, `sheet_view_overrides`, the automation's `window_views`, `window_captions`, `window_states`, the skin host's `object_selection`, the legacy `SaveWindow`, and `ModelRoot`'s per-sheet pane layout |
| Application flags and settings (1.2), Find settings, `PreviousSelections`, `OnKey`/`OnTime` | runtime `AppState` | replaces the per-instance fields of `WorkbookAutomation` and the per-session `ScreenUpdating` and event switch |
| Edit mode | runtime, set by the skin face under a lease (5.8) | the draft text stays in the page |
| The evaluator's user view | derived at the start of each calculation slice from the active window, or, with no window table, from the active workbook's stored views | one `Send` snapshot per slice with the full selection (areas and active cell) and the settings evaluation reads, including `ScreenUpdating` for CUBE |

How it meets the session:

- **Open.** The session parses `workbookView`/`sheetView` as today and keeps them as document data.
  When the window table exists (or is created later), it seeds one window per stored
  `workbookView`.
- **Save.** The runtime passes the workbook's windows to the session's save as `SaveViews`, the seam
  that already exists (`SavePolicy.views`, `crates/calc-host/src/save.rs:253-313`). With no window
  table the session writes its stored views unchanged, so a hosted run with no tier 2 saves the same
  views it loaded.
- **Structural edits.** The session reports the structural edit (`StructuralEdit`, deleted sheets)
  in its receipt; the runtime moves or drops every window's selections and scroll positions in one
  place.
- **Undo.** A history step records the window it happened in and that window's selection before
  and after; undo restores that window's selection if the window still exists, else the active
  window's.
- **Close.** Closing a workbook is a runtime command; it closes the workbook's windows and drops
  their records.

Why the runtime, not the session (hlr2 proposed the session): the window table must be creatable
on demand on a running runtime with nothing allocated before (dc-j5c2s); reading `ActiveCell` must
not need a borrow of the session that a handler may hold; `NewWindow`, `CloseWindow`, sheet deletion
and window activation touch windows of several workbooks at once; and `HostSession` then becomes
view-free. hlr2's point that save and close are per workbook is met by the save seam and by closing
through the runtime.

Freeze panes move from the authored model to the window record. Today freezing is an undoable model
edit; whether Excel's is undoable is a probe (section 9), and the command keeps an undo step only if
Excel's does.

### 5.4 One object model per runtime, scoped per caller (decided)

There is one `ExcelObjectModel` per runtime (tier 1): one `Application` identity, one table of
`Range` leases (so a `Range` passed from VBA to a COM add-in is the same lease), workbook and window
objects keyed by `WorkbookId` and `WindowId`. It holds no application state of its own: it reads and
writes the runtime.

Every caller gets a scoped facade that implements `calc_object_model::ObjectModel` and carries a
`CallerContext`:

- the actor (VBA project, add-in, COM client, Office.js add-in, hosting caller, agent), for audit and
  for deriving ingress (5.5);
- the calling workbook, for `ThisWorkbook` (today answered from the instance's own book,
  `automation.rs:326-331`);
- the grant: Off, Guarded or Unguarded per project or add-in, and `strict_file_provenance`
  (CODE_EXECUTION_POLICY), so a Guarded downloaded `.xlsm` and an Unguarded `.xlam` can share one
  runtime without sharing reach;
- the invocation, for `Caller` and `ThisCell`.

Built (dc-s5etu, `crates/calc-host/src/runtime/caller.rs`): `CallerContext { actor, grant, invocation }`, made
into a scope by `WorkbookAutomation::with_caller`. The grant checks the level the scope was given (Off, Guarded,
Unguarded) against the file's origin: a file marked as downloaded from the internet runs at most Guarded until a
person approves it (`Grant::approved`); Off stays Off. Protected View is not modelled. The invocation is the
calling cell, which `Application.Caller` answers outside an add-in call.

Where each `WorkbookAutomation` field goes:

| Field (`automation.rs:236-278`) | Destination |
|---|---|
| `runtime`, `handlers`, `fallback`, `ranges` | `ExcelObjectModel` (one per runtime) |
| `policy`, `host` | `CallerContext` (per caller) and the runtime's injected services |
| `snapshot` | removed: reads go to the runtime and the window table |
| `screen_updating`, `multithreaded`, `display_alerts`, `status_bar`, `default_file_path`, `find`, `clipboard`, `last_goto` (grows into `PreviousSelections`) | runtime `AppState` |
| `window_views`, `window_captions`, `window_states` | window table |
| `sheet_protect`, `in_place`, `style_handles` | the workbook's session (keyed by sheet within that workbook) |

`sheet_protect` and `in_place` are keyed by `SheetId` alone. Each workbook allocates sheet ids from
its own allocator (`IdAllocator<SheetId>`, `calc-value/src/id.rs`), so in one object model for
several workbooks those keys would collide; moving them into the session removes that. (hlr1 called
this a bug today; it is not, because today each workbook has its own `WorkbookAutomation`.)

`ObjectKey::BookWindow(workbook)` becomes `ObjectKey::Window(WindowId)`, and `Pane` gets a key
(`Pane { window, index }`). Objects that are COM by nature (`CommandBars`, `COMAddIns`, `IRibbonUI`)
are reached through an injected `OfficeUi` service, implemented by `calc-com-host` on Windows and
answering `NotAvailableHere` elsewhere, so VBA sees the same `CommandBars` COM clients see.

### 5.5 One command entry (decided)

One entry, `HostRuntime::execute(actor, command)`, plus `prepare(actor, commands) -> Prepared` and
`commit(Prepared)` for previews, with four command groups. Names are provisional.

- `SessionCommand` (exists): edits, entries, structure, calculation and modes, undo and redo, for
  one workbook. A model command that has a view effect (adding, moving, copying or deleting a sheet;
  the seven `Select` call sites of 2.4) carries the effect in the same receipt, applied by the
  runtime, so no face issues its own follow-up selection.
- `ViewCommand` (new): `Select { window, selection }`, `ActivateSheet`, `ActivateWindow`,
  `Scroll`, `Zoom`, `Freeze`/`Split`, `SetDisplayFlag`, `SetViewMode`, `NewWindow`, `CloseWindow`,
  `SetWindowState`. Each returns a receipt, bumps the view revision, is logged, raises the view
  events (SelectionChange, Activate, WindowActivate), and is an undo step only where Excel's is
  [open].
- `AppCommand` (new): `SetScreenUpdating`, `SetEnableEvents`, `SetStatusBar`, `SetDisplayAlerts`,
  `SetInteractive`, `SetVisible`, `BeginEdit`/`EndEdit`, `MarkCopy`/`MarkCut`/`ClearMark`,
  `RunMacro`, `RestoreMacroCheckpoint`, `OpenWorkbook`, `CloseWorkbook`.
- `HostInput` (new): RTD value, async and native return, user-function table change, clock tick,
  add-in load and unload, file identity change. Origin `Host`. Logged, so replay is complete.

Rules:

- **Ingress follows from origin.** A person's gesture through a view is UI order; macro, COM, C API,
  Office.js, hosting, agent and extension are automation order until an Excel recording says
  otherwise. `Actor` carries the origin and the window, not a free ingress field, which removes the
  bug of 3.1.
- **The log stores runtime commands.** `SkinIntent` is deleted, not moved: the skin face translates
  straight onto the four groups. `EnterSelection` becomes `SessionCommand::EnterAcross { window,
  text }`, resolved against that window's selection at execution.
- **Previews belong to the runtime.** The skin's preview, mixed model-and-presentation batches,
  proposals and `expects` conflict checks (`calc-skin-host/src/lib.rs:790-878`, `batch.rs`) run
  through `prepare`/`commit`, which the hosting API and Office.js can use too (SKIN_ARCHITECTURE 5.2
  item 5 already plans a non-committing `prepare` in `calc-host`).
- **Every authored change commits through one point**, including the view-part trail.

Each face is a translation:

| Face | Translation |
|---|---|
| Skin | `select` -> `ViewCommand::Select`; `Batch` -> `prepare`/`commit` of `SessionCommand`s; `ToggleGridlines` -> `ViewCommand::SetDisplayFlag`; `RunMacro` -> `AppCommand::RunMacro`; `watch` -> change-feed subscriptions; scroll reports -> `ViewCommand::Scroll` with cause `ClientEcho` |
| Object model | `Range.Select` -> `ViewCommand::Select`; `Window.Zoom` put -> `ViewCommand::Zoom`; `Application.StatusBar` put -> `AppCommand::SetStatusBar`; `Range.Value2` put -> `SessionCommand`; reads read runtime state |
| C API | through the object model (`c_api_commands.rs`), reached by `calc-xll-host` through a callback trait the composition root implements (the XLL host stays below `calc-host`) |
| Office.js | batches through a scoped object model; `onSelectionChanged` from the change feed |
| Hosting API | `SessionCommand` and bulk I/O directly; view and application commands available, never required |
| Host plumbing | `HostInput` through the wake handle |

The object model is not layered on the skin, and the skin is not layered on the object model. Both
sit on `execute`.

### 5.6 The change feed

One feed per runtime, filtered per subscriber: cell deltas (today's `HostDelta`), geometry and view
revisions, window list and selection changes with cause, application status (StatusBar text,
calculation state, ScreenUpdating, admission state), history entries, presentation requests (today's
`ViewRequest`, moved into `calc-session-types`), dialog requests, and the Office.js events.
`calc-skin-host` turns it into frames and withholds view frames while `ScreenUpdating` is off;
status and dialog events still pass. The Office.js face turns it into asynchronous events after the
synchronous handlers (API_FACES 5.4).

Synchronous requests are not on the feed: a cancellable UI event (`BeforeDoubleClick`,
`BeforeRightClick`, `BeforeClose` from a window's close button) is a runtime call the skin makes and
waits for, and a dialog request from running code waits for its answer (5.8).

### 5.7 How a skin connection attaches (decided)

- `connect(origin, policy)` gives a runtime-scoped connection with an application channel: window
  list, workbook open and close, StatusBar, admission, dialog requests, `ScreenUpdating`.
- A view binds with `attach(window)` or `follow_active()`, and rebinds when a macro activates
  another workbook or window. `New window` in the UI is `ViewCommand::NewWindow` and an attach to it.
- Two page connections of the same person (two tabs on `dnacalc serve`, the companion pane) attach
  to the same window by default, so they share its selection, as SKIN_ARCHITECTURE 6.4 already says
  for the companion pane. A person who wants separate cursors uses `New window`, as in Excel.
- Agents and extensions get a connection with no window, or a hidden window of their own; never the
  person's window by default. An agent that should move the person's cursor asks through the person's
  connection policy.
- Each connection carries the runtime's incarnation, so a surrogate restart (7) is a visible
  rebind, not a stamp mismatch.
- A view that is not the grid (Notebook, Model map) still shows a window: `ActiveCell` is the grid
  selection of that window, and a view's own item selection is the `item` of
  `calc_session_types::Selection`, outside Excel's model.
- **Scroll is a settled report, not a stream.** The page scrolls optimistically and reports the
  settled top-left cell, visible range and pixel size per window (throttled, with a client
  sequence). The runtime stores them for `ScrollRow`, `VisibleRange` and `UsableWidth`. A host
  `Scroll` event (from `Goto`, `SmallScroll`, a macro) moves the page; its own echoes do not.
- **Reload, per carrier.** Desktop WebView2 and `dnacalc serve`: the runtime outlives the page, and a
  reload reconnects to the existing windows. Browser: the runtime lives in a dedicated Worker the
  page starts, so a reload ends it; what survives is the journal store (`recovery_store.rs`) and what
  the recovery journal restores. A SharedWorker is not used.
- In the browser the page also relays other channels (Office.js add-in frames, the JavaScript
  custom-function Worker, extension Workers): it is a router as well as a view. A synchronous call
  from the runtime Worker into another Worker is impossible without `Atomics.wait`, so JavaScript
  custom functions there are asynchronous.

### 5.8 One call stack and admission (decided)

The runtime holds one call stack of frames (command id, actor, the session it borrows). It replaces
the frame and depth thread-locals listed in 3.4.

- **Nested calls.** A command issued from the running frame (an event handler's write, a macro's
  `Workbooks("B").Range("A1").Value = 2`, a handler's `Select` inside `SelectionChange`) is admitted
  as a child frame. A call into a workbook already borrowed further up uses the existing loan, as
  `CallStack::lend` and `with_loan` do (`calc-host/src/runtime/call_stack.rs`).
- **Borrow discipline.** The runtime's own cells (workbooks map, window table, `AppState`, feed) are
  borrowed only for the duration of one read or write, never across a session call, an event
  handler, a VBA step or a COM call. Events are raised by the runtime after the session returns from
  its commit or calculation step, with no session borrow held; the session reports the events due in
  its receipt. That is what retires the lent sessions on the call stack. The P22 ordering of 3.1 is unchanged: the runtime
  raises Change before or after calculation according to the ingress.
- **Top-level requests during a frame.** A request from another face while a frame runs is refused
  or queued: an inbound COM call gets `RPC_E_CALL_REJECTED` through the `IMessageFilter`
  (`CALLTYPE_TOPLEVEL`; `CALLTYPE_NESTED` callbacks from a sink we called are admitted as children)
  [rec, summary, for calculation]; page input queues behind the frame (`InputQueue`); host inputs
  queue.
- **Pumps inside a frame.** A message pump inside a frame (MsgBox, `DoEvents`, an outgoing COM call,
  an XLL dialog) serves only the frame's own children and the dialog's answer, as ADDIN_SURROGATE
  section 5's constrained pump specifies. How a running macro waits for a dialog in the browser
  Worker is an owner decision (10.2 D3).
- **Admission state** on the runtime, read by the message filter and the skin face alike:
  `Idle`, `Editing { window, lease }`, `Calculating`, `RunningMacro { interactive, cancel_key }`,
  `Modal`. It is published on the change feed before a macro's first step, so the page stops
  optimistic edits at once. Which of these make `Ready` False, and whether COM is refused in edit
  mode, are probes (section 9).
- **Edit leases.** `BeginEdit` returns a lease; a macro, RTD input or external edit that runs before
  `EndEdit` and touches the edited cell invalidates it, and the page keeps the draft and shows the
  conflict instead of dropping keystrokes.
- **Ownership** (dc-9cbv9): the runtime owns every session for its whole life. Nothing else holds a
  session by value: not `Server`, not `SkinHost`, not the VBA `Factory`.

### 5.9 What the skin and the object model share (objection 1)

They share the window table (5.3), the application state, the command entry and its ordering rules
(5.5), the history (one list per workbook, origins and windows recorded), the event fan-out (a
user's click and a macro's `Select` raise the same SelectionChange), the call stack and admission
(5.8), and the change feed. They do not share code paths above the runtime, and neither calls the
other. The skin's optimistic selection and scroll are caches with sequence numbers; the runtime's
values are the truth.

### 5.10 How the application is constructed (objection 2)

Section 4.9: the runtime first, then injected services and native faces bound to it, then workbooks,
then, only if there is a UI, the skin face, whose connections attach to windows. A UI is an optional
observer and commander of a running application, exactly as Excel's window is for a hidden Excel
that a COM client made visible. Section 6 makes the object model, the windows and the UI each
optional and lazy.

### 5.11 Crate boundaries

- `calc-host` holds `HostRuntime`, the window table, `AppState`, the call stack and the command
  groups. It names no VBA, skin, hosting or add-in crate: VBA loading and macro running, dialogs, the
  add-in callbacks, `OfficeUi` and the UI host are traits it declares and the composition root
  implements (the `BookFactory` pattern).
- `ExcelObjectModel` stays in `calc-host` (it is today's `WorkbookAutomation` reshaped).
- `calc-addin-host` and `calc-xll-host` keep their ceiling (`architecture.json:555-567`): they get
  `Rc<dyn ObjectModel>` and callback traits.
- `calc-skin-host` depends on `calc-host` and `calc-skin`; `calc-host-vba` on `calc-host`; the
  hosting crates on all of them; nothing below names the hosting crates (HOSTING_API 8).
- `ViewRequest` and `ViewId` move to `calc-session-types`, removing `calc-host-vba`'s dependency on
  `calc-skin`.

---

## 6. On-demand promotion (dc-j5c2s)

Owner requirement of 2026-12-01: a session driven through the hosting API runs below the object
model. On demand, and only then, it gains the object model, window records and a visible skin, on
the same running runtime, with nothing allocated or started before first use and results identical
with or without the upper tiers.

### 6.1 The tiers

| Tier | What exists | Allocated on first use |
|---|---|---|
| 0 | runtime, sessions, calculation, bulk I/O, host inputs, change feed | at `Runtime::new` |
| 1 | `ExcelObjectModel` (descriptor tables, handlers, lease table) and its scoped facades | first `runtime.application()` / `workbook.object_model()`, first VBA project that loads under a grant that runs it, first COM or Office.js caller, first C API command |
| 2 | the window table: one window per workbook seeded from its stored views, with Excel's defaults where the file has none (one window, first sheet, `A1`, zoom 100) | first view read or write: any tier-1 view member (`ActiveWindow`, `ActiveCell`, `Selection`, `Windows`, `Range.Select`, view events), a `ViewCommand` from the hosting API, an XLL command on the selection, tier 3 |
| 3 | a visible skin: a viewer attached to the runtime over the skin wire, showing its windows | `Application.Visible = True`, or the hosting call `runtime.show()` |

Tier 1 and tier 2 are independent (the hosting API can select without the object model); tier 3
needs tier 2 and creates it. Nothing demotes except tier 3 (`Visible = False` hides; 6.5).

What is identical without the upper tiers:

- **Calculation.** The evaluator's user view comes from the active window when tier 2 exists, and
  from the active workbook's stored views when it does not. Tier 2 seeds its first window from the
  same stored views, so a function reading `ActiveSheet` gets the same answer either way.
- **Saved files.** With no tier 2 the session saves the views it loaded (5.3).
- **Events.** View events exist only once something changes a view, which needs tier 2.
- **Commands.** Tier 0 commands go through the same `execute` with the same ordering.

Cost when unused: no descriptor parsing, no handler table, no lease table, no window records, no
viewer process, no listener. The tiers are `OnceCell`s on the runtime; tier-0 entry points never
check them. Acceptance (from dc-j5c2s): the hosting benchmark (HOSTING_API M3) shows the same bulk
write, recalculation and read throughput with no tier promoted as before this design.

### 6.2 Who shows the window (decided: a viewer process)

When the caller is a Python or .NET process, `Visible = True` starts a **viewer process** that
attaches to the runtime over the skin protocol, as the page attaches across the browser Worker
boundary. The runtime stays in the caller's process, on its owner thread.

- **The viewer** is the DNA Calc desktop executable in a viewer role (`dna-calc-desktop --attach
  <endpoint>` on Windows; the Linux desktop shell of `LINUX_DESKTOP_SHELL.md` on Linux). It holds
  no runtime: it is the page plus the shell, exactly the controller role of ADDIN_SURROGATE (window,
  page, no calculation), so one viewer serves both designs.
- **The wire** is the `calc-skin` protocol over a local pipe (a named pipe on Windows, a Unix
  socket on Linux) created by the runtime with an unguessable name and handed to the child on its
  command line; the viewer authenticates with a one-time token. Nothing listens on a network port.
- **The runtime side** is an in-process `SkinHost` over the runtime (tier 3 allocates it), served on
  the owner thread; the pipe's reader thread only queues requests through the wake handle.

Why not a UI thread in the caller's process: the runtime is `!Send`, so a UI thread would still talk
to the owner thread over a wire; WebView2 (or WebKitGTK) and an STA would load into a Python or
.NET process that may run its own GUI toolkit; a renderer fault would end the caller's process; and
two code paths (in-process UI and viewer) would have to be kept in step. The cost of the viewer is
its start time on the first `Visible = True` only.

`Visible = True` is synchronous: it returns once the viewer has attached and shown the window, so the
caller's next call (`Application.Hwnd`, `ActiveWindow.VisibleRange`) sees it. `Application.Hwnd`
answers the viewer's top-level window (window handles are valid across processes on Windows).

**Servicing the viewer.** The viewer's requests are served when the owner thread is in the runtime:

- in owner-thread mode (HOSTING_API 9 question 2, the opt-in owner thread), always;
- in caller-thread mode, during every API call, during `runtime.pump(timeout)` and
  `runtime.wait_until_hidden()`, and from the bindings' idle hooks: the Python binding installs an
  input hook while a window is visible (the interactive prompt then serves the window while it waits
  for input), and the .NET binding posts to the caller's `SynchronizationContext` when it has one.

So in the acceptance script, typing in the window while Python is idle at the prompt or inside
`pump` reaches the runtime at once; a script that is busy elsewhere sees the edit at its next call,
before that call runs. The default threading mode is an owner decision (10.2 D1).

### 6.3 Platform and startup conditions

`Visible = True` (and `runtime.show()`) succeeds only when all hold; otherwise it raises a typed
`NotAvailableHere { capability: "window", reason }` and `Visible` stays False:

| Condition | Windows | Linux |
|---|---|---|
| an interactive desktop | the process's window station is visible (not session 0, not a service) | `WAYLAND_DISPLAY` or `DISPLAY` set and connectable |
| the viewer is installed | found through `HostConfig.viewer`, else beside the bindings, else the installed DNA Calc | same |
| its renderer is present | WebView2 runtime | WebKitGTK |
| the host allows it | `HostConfig.allow_window` (default true for interactive processes, false when the hosting process declares itself a server) | same |
| the viewer attached in time | handshake within a timeout | same |

Reasons are named (`NoDesktop`, `NoViewer`, `NoRenderer`, `Disallowed`, `ViewerFailed`). wasm and
macOS answer `NotAvailableHere` until their viewer exists. A headless server that wants a person to
look uses an explicit hosting call instead (10.2 D4).

### 6.4 Edits flow both ways

The viewer's commands go through `execute` with `Actor { origin: User { view }, window }`; the
caller's writes reach the viewer through the change feed. The viewer's edits and the caller's writes
share one history per workbook, with origins recorded. Admission (5.8) orders them: while the caller
is inside a command, the viewer's input queues; while the person is editing a cell, a caller's write
to that cell invalidates the edit lease and the page shows the conflict.

### 6.5 Lifetimes

When the hosting process owns the runtime:

- **`Visible = False`** hides the window. The viewer stays running, hidden, so a later `Visible =
  True` is fast; it ends when the runtime is dropped.
- **The person closes the window.** Excel's rule for the application window is to quit (with save
  prompts) [doc for `UserControl`; the close behaviour itself is a probe, section 9]. A hosted runtime
  cannot quit its host's process, so closing the viewer's window is `Visible = False`: workbooks stay
  open, a `WindowClosedByUser` application event goes on the change feed, and
  `runtime.wait_until_hidden()` returns. Closing one workbook's window in the viewer is
  `Workbook.Close` with its events and save prompt.
- **The viewer crashes.** The runtime is unaffected; `Visible` reads False; the next `Visible = True`
  starts a new viewer, which attaches with a new incarnation.
- **The host drops the runtime while visible.** The viewer shows that the owning program ended and
  closes. Unsaved changes are the host's: a script that hands control to the person ends with
  `runtime.wait_until_hidden()` and then saves or not.
- **`UserControl`** reads True once visible, as documented; it does not extend the runtime's life
  beyond the host's handle.

When `dna-calc-desktop` owns the runtime (started by a person, or by COM with `-Embedding`), Excel's
rules apply as documented and probed: started by COM and hidden, `UserControl` is False and the
process ends when the last external reference is released and no window is visible (lock count plus
`LockServer`, `CoDisconnectObject` at shutdown, API_FACES 3.3 item 4); made visible, `UserControl`
is True and the person's close ends it.

### 6.6 ROT publication once visible

A hosted runtime does not publish itself in the Running Object Table, visible or not, unless
`HostConfig.publish_rot` is set (Windows only, owner thread must be a pumping STA). With it set,
becoming visible registers the `Application` and each saved workbook's file moniker, as
`dna-calc-desktop` does in registration mode 0 (API_FACES 3.3), so `GetObject(path)` from another
process reaches the hosted runtime; hiding keeps the registration, dropping the runtime revokes it.
`LocalAutomation` grows from one workbook registration to one per open saved workbook, updated on
open, save-as and close (today `calc-com-host/src/automation.rs:80` keeps one). Default off is an owner decision
(10.2 D2).

### 6.7 The XLL interface without windows

Off Windows the portable XLL interface (dc-tulby, loader dc-i85oz) loads C API add-ins into a hosted
session through the same `calc-xll-host` dispatcher; registration and worksheet calls need only tier
0. `xlcSelect`, `xlcFormula` without a reference and the other selection commands promote tier 2.
`xlGetHwnd` answers 0 with no viewer. On Windows, add-in frameworks that look for the XLMAIN, XLDESK
and EXCEL7 chain (Excel-DNA, xlOil; ADDIN_SURROGATE 3) need the hidden native window chain, which is
the add-in host's own concern, created when such an add-in loads; it is not tier 3.

### 6.8 Acceptance (dc-j5c2s)

1. The HOSTING_API Python example opens a workbook through `dnacalc`, calculates, takes
   `app = runtime.application`, sets `app.Visible = True`, sees the workbook in a window, types a
   value there and reads the recalculated result back in Python.
2. The hosting benchmark shows throughput unchanged when no tier is promoted.
3. Added here: the same script with `Visible = True` on a machine with no desktop gets
   `NotAvailableHere(NoDesktop)` and continues; a script that never touches `application` saves a
   file whose `bookViews` and `sheetView`s equal the loaded ones; a VBA function reading
   `ActiveSheet.Name` returns the same value before and after tier 2 is created.

---

## 7. Cross-cutting concerns

- **Threading and the COM STA.** `HostSession` and the runtime are `!Send`; one owner thread. On the
  desktop it is the STA that pumps WebView2, COM and the add-ins. Parallel evaluation threads and the
  XLL `$` pool read only the per-slice `Send` snapshot (5.3); RTD `UpdateNotify`, `xlAsyncReturn` and
  fetch completions enter through the wake handle as `HostInput`s. The `IMessageFilter` of API_FACES
  3.3 item 3 reads the runtime's admission state (5.8).
- **Out-of-process COM.** Works only if the runtime exists without a page (4.9): `LocalAutomation`
  published at once, zero workbooks allowed, `Application.Visible = True` from a client that started
  DNA Calc hidden attaches a skin to the running runtime (6.5 for the lifetime rules). With the
  surrogate, the objects live in the surrogate (COM pointers never cross, ADDIN_SURROGATE 3) while
  COM's `-Embedding` launch reaches the process it started; whether the controller may satisfy that
  activation by forwarding to the surrogate's class object is a Windows fact to check before
  surrogate Stage 4 is planned.
- **Add-in surrogate.** The cut is the skin wire plus two channels: the commit-durability exchange
  of ADDIN_SURROGATE 7 (every authored commit, from the page, VBA, an XLL or an out-of-process COM
  client, waits for the controller's durable append), and surrogate-initiated requests (dialogs,
  pickers, clipboard, window state, `Visible`), which may arrive with no open controller request
  (`parent = None`) when an out-of-process COM client runs a macro that shows a `MsgBox`. The unit in
  the surrogate is the runtime with all its workbooks, because add-ins are loaded once per
  application and serve every workbook (10.2 D6). Three kinds of window exist: the Excel `Window`
  record (runtime, surrogate), the hidden native XLMAIN/XLDESK/EXCEL7 chain add-ins inspect
  (surrogate), and the visible window the person uses (controller). `Application.WindowState`,
  `Window.Width` and similar reach the controller's window through named requests. The controller
  journals the latest window records with the commit stream, so a restarted surrogate restores the
  person's sheet, selection and scroll, and the open-workbook list so it can re-publish ROT entries.
- **Guarded and Unguarded.** Policy is runtime state, decided per caller through `CallerContext`
  (5.4). View and application commands carry no capability reach, except `Application.Run` and
  anything that opens files (descriptor `reach`).
- **Wasm.** The runtime, sessions, object model and skin host run in the Web Worker; the page holds
  UI-only state and relays other channels (5.7). Reload per carrier (5.7). A running macro that needs
  a dialog answer cannot block the Worker on the page (10.2 D3).
- **Several workbooks and windows.** The runtime lists workbooks and windows; `Workbooks.Open` from
  a macro gets a window like any other workbook (its `Window.Visible` in a hidden Excel is a probe);
  the UI shows the window list. `CalculationDomain` becomes the runtime's calculation scheduler over
  its workbooks (dc-9cbv9). Which workbook's calculation settings apply when several are open is a
  probe.
- **Event re-entrancy.** Nested commands with parent records, run from the runtime's call stack
  (5.8). A handler's `Select` inside `SelectionChange` is the same kind of nested command as a
  handler's write inside `Change`; Excel's depth is a probe.
- **ScreenUpdating batching.** One flag in the runtime; frames withheld for every skin connection
  while it is off; status, admission and dialog events still pass; CUBE reads the same flag through
  the slice snapshot. Today's skin host leaves frames withheld after a macro that left it off
  (2.2); what Excel does at macro end is a probe.
- **Undo across UI and macro edits.** One history per workbook today; Excel's undo list scope is a
  probe. Macro runs grouped on every route (today only the new skin route groups them);
  automation writes recorded with their origin; `Application.Undo` and `OnUndo` read and write the
  same history, following the documented and recorded rules of 1.4.
- **A running macro and user input.** `Interactive = False` and a running macro block page input
  at the runtime's admission, not in the page. Esc and Ctrl+Break follow `EnableCancelKey` [doc];
  whether the owner thread can see the key while a macro runs depends on the macro execution model
  (10.2 D3).
- **Formula Explorer (skin 0).** Level 0 stays outside this stack: no `calc-host`, no runtime, no
  windows (dependency ceiling). Its `ValuesOnly` application answers `ActiveSheet` and `Selection`
  from its scratch view. Inside DNA Calc the Explorer tool works on a `Trial` snapshot taken from the
  active window (`TrialFor`, SKIN_ARCHITECTURE 4.6).
- **Persistence.** On save, each window's records are written to `workbookView` and its sheets'
  `sheetView`s, whatever route saves. Today the saved views depend on the route: the legacy page
  supplies `SaveWindow` (`apps/dna-calc-worker/src/server.rs:4140-4258`), other routes save the
  file's views plus `sheet_view_overrides` (`crates/calc-host/src/save.rs:253-313`). The scroll
  position is saved as Excel saves it (`topLeftCell`) [ECMA]; DNA Calc's own camera (Model map pan
  and zoom) stays in local storage. This revises SKIN_ARCHITECTURE decision 14 (10.2 D5).

---

## 8. Gaps, milestones and consequences

### 8.1 Gaps in the code

- **G1. The desktop's new page has no object model** (`app.rs:327-356`).
- **G2. Two `WorkbookAutomation` instances per workbook** with separate application state (2.3).
- **G3. No window entity**; window state in object-model maps keyed wrongly (`window_views` per
  sheet); freeze panes per sheet in the authored model.
- **G4. Application state is per workbook or per object-model instance**: `EnableEvents`,
  `ScreenUpdating`, `StatusBar` (two copies), `DisplayAlerts`, `CutCopyMode`, `Calculation`,
  `MultiThreadedCalculation`, `DefaultFilePath` (three copies), Find settings.
- **G5. Selection is incomplete**: object selection only in the skin host, no chart elements, no
  sheet groups, a one-cell evaluator user view, merge expansion only on the legacy route.
- **G6. Side doors** (3.3): view setters, host inputs, agent navigation, the view-part trail.
- **G7. The UI owns the session** (4.8): reload replaces the workbook; COM waits for a page;
  `Workbooks.Open` from a macro makes an invisible workbook; every composition opens a blank book.
- **G8. No dialog channel** from running code to the page and back; headless answers only.
- **G9. Scroll position has three unconnected copies.**
- **G10. `StatusBar`, `DisplayAlerts`, `Interactive`, edit mode reach no UI**; frames stay withheld
  after a macro leaves `ScreenUpdating` off.
- **G11. Undo grouping of macro runs differs by route.**
- **G12. Clipboard mark has three copies**, and the skin's has no cut.
- **G13. `calc-host-vba` depends on `calc-skin`** for `ViewId` and `ViewRequest`.
- **G14. Ingress is chosen, not derived**: skin batches from agents and extensions commit in UI order.
- **G15. Macro-set sheet protection and AdvancedFilter state are invisible to the page.**
- **G16. Office.js runtime connection and C API command dispatch remain open** (`dc-17spk.21` and
  `dc-17spk.17`).
- **G17. The ribbon and extra page channels are side channels** outside both wires (4.1 item 10).
- **G18. `LocalAutomation` registers one workbook; `LockServer` does nothing.**

### 8.2 New milestone: construction inversion (before dc-jq042)

**Scope.** The desktop, the browser worker and `serve` build the runtime first and attach the page
(4.9). One `ExcelObjectModel` per runtime with scoped callers (5.4), application state in the runtime
(G2, G4), the window table with `ViewCommand` (G3, G6 view setters), the skin host over the runtime
instead of a session (4.10), `LocalAutomation` published with no page, zero workbooks allowed, the
call stack replacing the frame thread-locals (5.8). The legacy page keeps working during the
milestone by attaching its `Server` to a runtime window instead of owning a session.

**Acceptance.**

1. On the desktop with the new page, a COM client and a VBA macro: a selection made by any one of
   the three is the selection the other two read; `Application.StatusBar` set by the macro is the
   value the COM client reads and the page shows; a `Range.Copy` by the macro is the page's marked
   copy and the COM client's `CutCopyMode`.
2. An out-of-process COM client (`-Embedding`) starts DNA Calc with no page, calls
   `Workbooks.Add`, writes, calculates and reads; no WebView is created until `Visible = True`.
3. A headless hosting run reads `ActiveCell` and `Selection` as the recorded hidden-Excel answer does
   (1.3), including the multi-cell `$B$2:$C$3` selection through a VBA function.
4. A desktop page reload keeps the workbook, its selection and scroll.
5. Every existing test and the corpus counts unchanged.

Bead dc-rfrsj. It blocks dc-jq042, which then proceeds in the reshaped form of 3.4. dc-9cbv9 (the
runtime owns every session) and dc-87f1t (the call stack of 5.8) are steps inside it, before the
object model, face routing and skin steps that need them (8.3).

### 8.3 Consequences for the hosting milestones

| Milestone | What stands | What changes |
|---|---|---|
| **M1** (dc-nm4hb, closed) | `HostRuntime` for workbooks; `SessionCommand` and `execute`; `calc-session-types`; `calc-host` without `calc-skin`; public stepping and seed; the leak fix for explicit runtimes | Its acceptance "UI-free core" reads "no UI and no live view state in the session". dc-9cbv9 (one registry: the runtime owns every session, the ownership rule of 5.8) and dc-87f1t (the frame thread-locals replaced by the call stack, so a command issued from a running handler is a child frame) move inside the construction milestone, before its object-model, face-routing and skin steps, which need them (found while implementing and in review, 2026-12-01). dc-jq042 follows the milestone (8.2): it changes the log's type and deletes `SkinIntent`. `DEFAULT_RUNTIME` (`books.rs:178-179`) still leaks by design. |
| **M2** (`calc-hosting`, `HostConfig`) | `HostConfig` as environment; Guarded by default | `calc-hosting` wraps the runtime, not a session; tiers 1-3 are lazy `OnceCell`s on it (section 6); `HostConfig` gains `allow_window`, `viewer`, `publish_rot`. The acceptance run also reads `ActiveCell`/`Selection` headless, promoting tier 2. |
| **M3** (bulk buffers, internal drivers) | unchanged | Drivers move onto the runtime-first construction; the throughput benchmark doubles as the "no tier promoted" check of 6.1. |
| **M4** (C ABI, COM handoff) | unchanged | `dnacalc_acquire_application` promotes tier 1 on a running runtime and needs no page; the C ABI gains `dnacalc_set_visible`/`dnacalc_pump`. |
| **M5** (Python, .NET, Touchstone) | unchanged | The Python and .NET packages carry the idle hooks of 6.2; the dc-j5c2s acceptance (6.8) runs here. |
| **M6** (desktop and worker convergence) | goal stands | The construction half moves into 8.2; M6 keeps the retirement of the legacy page with SKIN_ARCHITECTURE M3, and Office.js against a scoped object model on the runtime (API_FACES 5.2). |

The skin plan (SKIN_ARCHITECTURE section 16) changes the same way: `calc-skin-host` connects to the
runtime and attaches to windows instead of owning a session (M2), and the M3 switch commit deletes
the legacy `Server`'s use of a runtime window along with the legacy page; `calc-office-js` drops
`dna-calc-protocol` before that commit deletes it.

---

## 9. Excel behaviour to record

Each item is a probe under `tools/excel-session/on-private-desktop.ps1`, reading only through
public interfaces. Several need a visible Excel driven through its UI on the private desktop.

1. **Undo scope.** In a visible Excel with Book1 and Book2 open, type in Book1!A1, then Book2!A1,
   activate Book1 and press Ctrl+Z twice; record which edits are undone.
2. **Automation writes and the undo list.** Type in A1 through the UI, then write B1 from an
   out-of-process COM client, then press Ctrl+Z; record whether A1's edit is still undoable. Repeat
   with the write from a macro. (ww27 already records `Application.Undo` failing through COM after
   macro writes.)
3. **Close and the undo list.** Edit Book1 and Book2, close Book2, press Ctrl+Z in Book1; record
   whether Book1's edit is undone.
4. **Undoable view changes.** After Freeze Panes, Zoom, Select, a sheet switch and a window
   activation each, press Ctrl+Z; record which revert.
5. **ScreenUpdating at macro end.** Start with `ScreenUpdating` True in a visible Excel; run a macro
   that sets it False and ends; read it from a second macro and from COM. Repeat with the property
   set False by an out-of-process COM client and no macro.
6. **COM during cell edit.** Put a cell in edit mode (F2) in a visible Excel; call `Range.Value` and
   `Application.Ready` from an out-of-process client; record the HRESULTs and values.
7. **Ready.** Read `Application.Ready` from an out-of-process client during a long calculation,
   during a running macro that loops with `DoEvents`, and while a `MsgBox` is shown.
8. **Calculation settings with several workbooks.** Open a Manual-saved workbook, then an
   Automatic-saved one, and the reverse order; read `Application.Calculation`; change it, save both,
   read each file's `calcPr`. (ww22 `MultiBookCalculation.json` covers `Calculate` across books, not
   the mode.)
9. **Select inside a merge.** `Range("B2").Select` where B2:C3 is merged; read `Selection.Address`
   and `ActiveCell.Address`; repeat with `Activate`.
10. **SelectionChange on a sheet switch.** Activate a sheet whose remembered selection differs from
    the current one; record whether `Worksheet_SelectionChange` fires besides Deactivate/Activate.
11. **Nested SelectionChange.** A handler that selects another cell, with a depth counter and
    `EnableEvents` left on; record the depth reached and whether Excel stops it.
12. **Scroll and visible range in a hidden window.** In a hidden Excel, `Goto Range("Z500"),
    Scroll:=True` and `ScrollRow = 200`; read `VisibleRange`, `UsableWidth`, `UsableHeight`; save
    and read `sheetView/@topLeftCell`.
13. **Workbooks.Open from a macro in a hidden Excel.** Read the new workbook's `Windows(1).Visible`.
14. **Activation events in a hidden window.** Same probe with `Visible` False and True; record
    `Activate`, `SheetActivate` and `WindowActivate` (ww24 saw none hidden).
15. **Workbooks at automation start.** `CreateObject("Excel.Application")`, then read
    `Workbooks.Count` and `Windows.Count`.
16. **UserControl and lifetime.** After `CreateObject`, read `UserControl`; set `Visible = True` and
    read it again; release all references and record whether the process ends; with `Visible =
    True`, close the window through the UI while the client holds a reference and record what the
    client's next call returns.
17. **Two windows.** `NewWindow`, select different cells in each, read each window's `ActiveCell`,
    `Caption` and `WindowNumber`; record which window's `SelectionChange` fires; save and read
    `bookViews` and `sheetView/@workbookViewId`; reopen and count windows.
18. **Freeze per window.** Freeze panes in window 1 only; read window 2's `FreezePanes`; save and read
    both `sheetView`s.
19. **ScrollArea and EnableSelection persistence.** Set both, save, reopen, read them.
20. **Find settings shared with the dialog.** `Range.Find What:="x", LookAt:=xlWhole`, then open
    the Find dialog through the UI and record the Match entire cell contents box; then change the
    box and call `Range.Find` without `LookAt`. Also record whether the settings are per application
    across two workbooks.
21. **CutCopyMode after an unrelated edit.** `Range("A1").Copy`, then write C1 from a macro and from
    the UI; read `CutCopyMode` each time. Answered 1 January 2027 (16.0.20729): typing ends the copy, also
    with Esc after it, and nothing is left to paste; what a macro writes leaves it on.
    Answered for the keyboard (Excel 16.0.20729, 1 January 2027): typing a value and Enter, or typing and Esc, ends the
    copy, and no paste works after it (`typing-ends-copy` in docs/reviews/findings.tsv).
22. **StatusBar and DisplayAlerts after a macro.** Set both in a macro that ends; read them from a
    second macro and from COM.
23. **Esc in a running macro.** A loop with `EnableCancelKey = xlErrorHandler`; send Esc through the
    UI; record the error number and where it is raised.
24. **Grouped sheets.** Select Sheet1 and Sheet2 as a group, enter a value in the UI and through
    `Selection.Value`; read both sheets.
25. **Cancellable UI events.** `BeforeDoubleClick` with `Cancel = True`: record whether edit mode
    is entered; `BeforeRightClick` likewise for the menu.
26. **Caption and maximised state across save.** Set `Window.Caption` and `WindowState =
    xlMaximized`, save, reopen, read both.
27. **Per-sheet memory of selection in session.** Select B2 on Sheet1, switch to Sheet2 and back,
    read `ActiveCell` (the in-session counterpart of the saved `sheetView`).

---

## 10. Decisions

### 10.1 Made in this revision

1. View state lives in one window table in `HostRuntime`, created on first use; `HostSession` keeps
   only the file's stored views as document data; window ids are numbered per workbook (5.3).
2. One `ExcelObjectModel` per runtime, with a scoped facade per caller carrying a `CallerContext`
   (actor, `ThisWorkbook`, grant, invocation); every `WorkbookAutomation` field has a destination
   (5.4).
3. One command entry with four groups (`SessionCommand`, `ViewCommand`, `AppCommand`, `HostInput`)
   and `prepare`/`commit`; ingress derived from origin; the log typed as runtime commands;
   `SkinIntent` deleted; model commands carry their view effects (5.5).
4. A skin connection is runtime-scoped with an application channel; views attach to windows and
   rebind; same-person tabs share a window; agents and extensions get none by default; connections
   carry the incarnation (5.7).
5. Scroll is a settled report from the page, stored in the runtime and saved as Excel saves it (5.7,
   7).
6. Re-entrancy is one runtime call stack; leaf-scoped borrows; events raised with no session borrow
   held; top-level requests refused or queued during a frame; admission state shared by the message
   filter and the skin; edit leases (5.8).
7. Browser reload ends the Worker's runtime; recovery is the journal store; no SharedWorker. Desktop
   and `serve` reconnect to the living runtime (5.7).
8. Construction inversion is its own milestone before dc-jq042, with the acceptance of 8.2.
9. Promotion tiers 1-3 are lazy `OnceCell`s; a window for a Python or .NET caller is shown by a
   viewer process over the skin wire on a local pipe; `Visible = True` is synchronous and fails with
   a typed `NotAvailableHere` reason; the viewer's close button hides (6).
10. `calc-host` names no VBA, skin, hosting or add-in crate; services are injected traits;
    `AddinHost` and the XLL host get `dyn ObjectModel` and callbacks (5.11).

### 10.2 Owner decisions (2026-12-01)

The owner accepted the recommendations for D1-D5 as written. D6 is replaced: see the end of this
section.

- **D1. Default threading for the hosting API, given visible windows.** Options: (a) caller-thread
  affinity by default, with windows served during calls, `pump`, and the bindings' idle hooks;
  (b) the owner thread by default, so a window is always live, at the cost of marshalling every call.
  Recommendation: (a), as HOSTING_API 9 question 2 already leans, with `owner_thread=True` one
  argument away.
- **D2. ROT publication of a hosted runtime.** Options: never; opt-in through `HostConfig`; on by
  default once visible. Recommendation: opt-in, because a library process that other processes can
  attach to is a surprise and a Guarded-reach question.
- **D3. How a running macro waits for a dialog, `DoEvents` and Esc.** Options: (a) a nested,
  constrained pump on the owner thread (works on the desktop today; impossible in the browser Worker
  without `Atomics.wait` and cross-origin isolation); (b) CalcVBA runs a macro in resumable slices,
  so a dialog suspends the run and the owner loop keeps turning (works on every carrier, live
  StatusBar and Esc for free, but CalcVBA work). Recommendation: (b) as the target, (a) on the
  desktop until CalcVBA can suspend, typed refusals for browser dialogs meanwhile.
- **D4. No display.** Options: `Visible = True` raises `NotAvailableHere`; or it falls back to
  serving a loopback URL. Recommendation: the typed refusal, plus an explicit hosting call
  `runtime.serve_view()` that returns a loopback URL a person opens in a browser; never implicit.
- **D5. Scroll saved to the file** (revises skin decision 14, which kept it in local storage to
  avoid noisy diffs). Recommendation: save `topLeftCell` as Excel does; keep the Model map camera
  local.
- **D6, replaced (owner, 2026-12-01).** The owner understood the add-in surrogate as the Office.js
  integration only. It is not: ADDIN_SURROGATE.md is the process boundary for native add-ins (XLL,
  Excel-DNA, xlOil, COM add-ins), and an implementation exists for the Formula Explorer (Stage 3,
  dc-r0vsc: `apps/dna-onecalc-desktop/src/surrogate.rs`, `crates/calc-surrogate-wire`); DNA Calc's
  Stage 4 is design only. The owner's ruling: the surrogate architecture is revisited on its own
  (bead dc-yn0th), and it does not affect the host layering here. So this document assumes no
  surrogate: the runtime runs in the application process, and nothing in sections 5-8 depends on
  where add-ins run. Office.js add-ins (API_FACES 5.2) run on the runtime's object model like the
  other faces.

---

## Appendix A. Review record

Both reviews were checked against the code at `182908799`. "Accepted" means the change is in this
revision.

### A.1 hlr2 (Opus 5.5, blind pass first)

| Finding | Outcome |
|---|---|
| B.1 host inputs bypass the command route | Accepted: 3.1, 3.3, `HostInput` group (5.5). Verified `app.rs:692, 753, 865`, `lib.rs:543-555`. |
| B.2 skin commits every connection as UI ingress | Accepted: 3.1, G14, ingress derived (5.5). Verified `session.rs:1311-1336`, `lib.rs:949-951`. |
| B.3 agents move the person's cursor | Accepted: 3.3, 5.7. Verified `lib.rs:737-787`. |
| B.4 model commands have view consequences; seven `Select` sites | Accepted: 2.4, 5.5. Verified. |
| B.5 a per-runtime object model needs a caller context (`ThisWorkbook`) | Accepted: 5.4. Verified `automation.rs:326-331`. |
| B.6 Find settings shared [doc] | Accepted: 1.1, 2.2. Microsoft's `Range.Find` remarks confirm. |
| B.7 more active-sheet copies | Accepted: 2.2. Verified `native.rs:926-932`, desktop `automation.rs:145-151`. |
| B.8 thread-local inventory incomplete | Accepted: 3.4, 5.8. Verified the full list. |
| B.9 pumps during a running frame | Accepted: 5.8. |
| B.10 amend API_FACES 5.2 and ADDIN_SURROGATE 2 | Accepted: both amended in this change. |
| B.11 log record written last | Accepted: 3.2. Verified `session.rs:1585-1593`. |
| B.12 `SessionCommand` is a façade over `SkinIntent` | Accepted: 3.4, 5.5. |
| C.1 browser reload claim wrong | Accepted: 4.3, 5.7. |
| C.2 nested SelectionChange "as in Excel [doc]" | Accepted: marked [open], probe 11. |
| C.3 `Ready` edit-mode reading not in the doc | Accepted: Microsoft's page says only ready / not ready. hlr1 claimed the opposite; rejected there. |
| C.4 "one route" overstated | Accepted: 3.1 "one commit point for authored changes" with the exceptions. |
| C.5 one intent, seven call sites | Accepted. |
| C.6 citation drift; stale HOSTING_API 3 facts | Accepted: fixed; HOSTING_API 3 replaced. |
| D.1 decide one object model per runtime; field moves | Accepted: 5.4. |
| D.2 whole window record in the session | **Rejected** in favour of the runtime window table (5.3): lazy creation on a running runtime (dc-j5c2s), reads without a session borrow, cross-workbook window operations; its save and close argument is met by the `SaveViews` seam and runtime-level close. Its per-workbook window numbering is **accepted**. |
| D.3 runtime-scoped connection, attach/rebind, agents windowless, incarnation | Accepted: 5.7. |
| D.4 prepare/commit, host-input group, ingress derived, log typed, `SkinIntent` deleted | Accepted: 5.5. |
| D.5 page as router; reload per carrier; JS custom functions async in the browser | Accepted: 5.7. |
| D.6 zero workbooks; message filter on runtime state; class factory with a surrogate | Accepted: 4.8, 5.8, 7; probe 15. |
| D.7 one runtime call stack | Accepted: 5.8. |
| D.8 three windows; journalled view records; incarnation | Accepted: 7. |
| E.5 construction-inversion milestone | Accepted: 8.2. |

### A.2 hlr1 (Gemini Neon xhigh)

| Finding | Outcome |
|---|---|
| A.2 wrong citations (21) | Accepted where confirmed: `book.rs` ranges and `OwnedBook` ownership; `Server` at `server.rs:480-515`; `set_active_sheet` is the COM projection; `lib.rs:96-100`; `client.rs:680-698`; 3.2 order; desktop order (`prepare_process` first, `WebView::create` before `Server::new`); `--engine` range; preview worker `setTimeout` at `:36-54`; the line slips 11-21. `exec.rs:8` in its own report is line 9. |
| A.3 wrong statements: Office.js "not built" | Accepted: `calc-office-js` and `calc-js-host` are built; the executor is wired to no app (verified: no caller outside the crate). |
| A.3 desktop pickers through `calc_vba::dialog` | Accepted: wrong; the desktop's COM host answers `NotAvailableHere`, its own dialogs are native; the legacy browser worker uses `DialogAnswers`. |
| A.3 `record_trail` bypass; Calculate events deferred; `AfterCalculate` observers only | Accepted: 3.1, 3.2. Verified `session.rs:2303-2313`, `events.rs`. |
| A.3 `window_views` keyed per sheet; `ScreenUpdating` withholding after a macro; second `StatusBar`; extra `WorkbookAutomation` fields; `c_api_commands` unwired; harness count | Accepted: 2.2, 2.3, 3.1, 4.6 (thirteen files counted, not twelve). |
| B.1 `P06/*/receipt.json` does not exist | Accepted: cited the P14 receipt. |
| B.1 CUBE and `COM_STA2` are summaries | Accepted: marked "[rec, summary]". |
| B.1 overclaimed [ECMA] (`ScrollArea`, `EnableSelection`, `Caption`, maximised, `Saved`, `ReadOnly`, `tabSelected`) | Accepted: 1.2 retagged; `tabSelected` moved to window × sheet (verified in `calc-doc` save code). Its statement that `ScrollArea` "resets on reopen" is not in Microsoft's page: **rejected** as a fact, kept as probe 19. |
| B.2 `Ready` False during calculation, macros and dialogs per Microsoft Learn | **Rejected**: the page says only ready / not ready (fetched 2026-12-01). Kept as probe 7. |
| B.2 `ScreenUpdating` restore "already recorded" in ww23/ww27 | **Rejected** as settling it: those sessions start with it False (P14 `baseline_before`). Probe 5 starts from True. |
| B.2 undo partly recorded in ww27 | Accepted: 1.4. |
| B.2 ww24: activation events did not fire hidden | Accepted as a caveat; ww24 itself calls the event order unmeasured, so whether it is Excel's rule is [open] (probe 14). |
| B.2 section 1.5 overstated | Accepted: 1.5 rewritten. |
| B.2 section 6 `Workbooks.Open` visibility contradicts 7.2 Q10 | Accepted: now a probe only. |
| B.2 "multi-area" should be multi-cell | Accepted. |
| C.1 missing shared state | Accepted for state in code (Find, multithreaded, default path, `CalculateBeforeSave`, protection, `in_place`, XLL status, command bars and ribbon, Office.js handles, object multi-selection) and for the Excel members that carry view or application state (1.1, 1.2). The long tail (outlines, tables, comments, names, hyperlinks, `FlashFill` and the other entry settings) is not listed member by member: each is application, workbook or sheet state that the scope rules of 1.2 place without new design. |
| C.2 missing constructions | Accepted: extras and ribbon channels, `serve` threading, Office.js, JS host, `c_api_commands`, Formula Explorer modes, harness drivers (4.1-4.6). The surrogate's two-process construction is covered in 7; a full controller/surrogate construction order is left to surrogate Stage 4. |
| D.1 `AddinHost` cannot take `HostRuntime` | Accepted: verified `architecture.json:555-567`; 4.9, 5.11. |
| D.1 `HostRuntime` cannot name `calc-host-vba` | Accepted: injected traits (4.9, 5.11). |
| D.1 synchronous cancellable UI events missing | Accepted: 1.4, 5.6. |
| D.2.1 re-entrancy and borrow discipline | Accepted: 5.8. |
| D.2.2 threading: per-slice `Send` snapshot, wake handle, `CALLTYPE_NESTED` | Accepted: 5.3, 5.8, 7. |
| D.2.3 reload, dialog deadlock in wasm, scroll ping-pong, edit race | Accepted: 5.7, 5.8, D3. |
| D.2.4 lazy UI on `Visible = True`, multi-workbook ROT, lifetime state machine | Accepted: section 6, 6.6. |
| D.2.5 surrogate scope change, durability hook, unsolicited dialogs | Accepted: 7, D6, ADDIN_SURROGATE 2 amended. |
| D.2.6 window table in the runtime; `FreezePanes` off `ModelRoot`; history without window; frames without window | Accepted: 5.3 (verified `definitions.rs:755-777`, `history.rs:163-172`, `calc-skin/src/workbook.rs:1344-1350`). |
| D.2.7 macro slicing and suspend-on-dialog | Left to the owner (D3), recommended as the target. |
| D.3 `ScopedObjectModel`; key collisions; `OfficeUi` provider | Accepted (5.4), except that the `SheetId` collision is not a bug today (each workbook has its own `WorkbookAutomation`); it would become one in a merged object model. |

### A.3 Documents amended in the same change

- `docs/architecture/HOSTING_API.md` section 3: diagram and text replaced.
- `docs/design/front-end/SKIN_ARCHITECTURE.md`: section 0 item 3, section 4.2, section 13, section 16
  (M2, M3 rows), with a pointer here.
- `docs/architecture/API_FACES.md` section 5.2: the batch runs on a scoped object model over the
  runtime, not the legacy `Server`.
- `docs/architecture/ADDIN_SURROGATE.md` section 2: the unit is the runtime; the seam that crosses is
  the skin wire plus the durability and surrogate-request channels.
- Not amended here (outside this change's scope): the "Where it sits" figure of
  `docs/design/hosting-api/guide.html`, which still shows the old layering.
