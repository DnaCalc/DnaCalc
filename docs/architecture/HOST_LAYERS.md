# Host layers: the skin, the object model, the session and the runtime

Status: draft for independent review (bead dc-k4jeh, 2026-12-01). Written against master at
`edabc557c`. Nothing here is built. It holds dc-jq042, dc-9cbv9 and dc-87f1t until reviewed.

This document answers the owner's objections of 2026-12-01 to the layer diagram of
`docs/design/hosting-api/guide.html` (the "Where it sits" figure) and `docs/architecture/HOSTING_API.md`
section 3:

1. The skin layer has an active cell just as the object model has `ActiveCell`. What do the skin
   layer and `calc-object-model` share, and how do they relate?
2. The skin layer cannot sit beside the host runtime without talking to it. How is the application
   constructed?
3. Before more refactoring, the details behind the picture must be right.

The short answer, argued below:

- **View state is object-model state.** Windows, the active sheet, the selection, the active cell,
  scroll position, zoom, panes and the display flags are members of Excel's object model, and they
  exist in a hidden or automated Excel too. They are not "UI". The layer under the faces must hold
  them, once. "UI-free" (no pixels, no toolkit) is right for seam 1; "view-free" is wrong.
- **The skin is a face, like COM.** It translates its wire (`SkinIntent`, batches, operations,
  frames) onto the same runtime commands the object model's members translate onto. The skin and the
  object model share the window model, the application flags, the command route, the history and the
  change feed; they do not call each other.
- **The runtime is built first and the UI attaches to it.** Today the page's worker owns the
  workbook session and the object model reaches it through the page (section 4). That ordering has
  to invert before COM out of process, the surrogate, the hosting API and page reloads can work on
  one session.

Sources are marked: **[doc]** Microsoft's public object-model, C API or Office.js reference;
**[ECMA]** the published SpreadsheetML format (ECMA-376 Part 1, `bookViews`/`workbookView`,
`sheetView`, `pane`, `selection`); **[rec]** an Excel answer recorded in this repository; **[open]**
not established here and to be measured. No Excel fact here comes from anywhere else
(`docs/plan/CLEAN_ROOM.md`).

---

## 1. Excel's own model as the reference

### 1.1 The members

| Object | View members (abridged) | Source |
|---|---|---|
| `Application` | `ActiveWindow`, `ActiveWorkbook`, `ActiveSheet`, `ActiveCell`, `Selection`, `Windows`, `Goto`, `ScreenUpdating`, `StatusBar`, `DisplayAlerts`, `Interactive`, `Ready`, `EnableEvents`, `Calculation`, `CalculationState`, `CutCopyMode`, `Undo`, `OnUndo`, `Visible`, `UserControl`, `WindowState`, `Cursor`, `Dialogs`, `InputBox`, `GetOpenFilename` | [doc] |
| `Window` | `ActiveCell`, `ActiveSheet`, `ActivePane`, `Selection`, `RangeSelection`, `SelectedSheets`, `ScrollRow`, `ScrollColumn`, `VisibleRange`, `Panes`, `Zoom`, `FreezePanes`, `Split`, `SplitRow`, `SplitColumn`, `DisplayGridlines`, `DisplayHeadings`, `DisplayFormulas`, `DisplayZeros`, `DisplayOutline`, `DisplayWorkbookTabs`, `DisplayHorizontalScrollBar`, `DisplayVerticalScrollBar`, `View` (normal, page break preview, page layout), `WindowState`, `Visible`, `Caption`, `WindowNumber`, `NewWindow`, `Activate`, `SmallScroll`, `LargeScroll`, `ScrollIntoView` | [doc] |
| `Pane` | `ScrollRow`, `ScrollColumn`, `VisibleRange`, `Activate` | [doc] |
| `Workbook` | `Windows`, `NewWindow`, `Activate`, events `WindowActivate`, `WindowDeactivate`, `WindowResize`, `SheetSelectionChange`, `SheetActivate`, `SheetDeactivate` | [doc] |
| `Worksheet` | `Activate`, `Select(Replace)`, `ScrollArea`, `EnableSelection`, events `SelectionChange`, `Activate`, `Deactivate` | [doc] |
| `Range` | `Select`, `Activate`, `Show` | [doc] |
| C API | `xlcSelect`, `xlcActivate`, `xlcWorkbookActivate`; commands with an omitted reference act on the selection (`xlcFormula`, `xlcClear`); `xlcEcho` is ScreenUpdating; `XlSRef12` operands are on the active sheet | [doc] (`docs/architecture/API_FACES.md` 4.1-4.2, `crates/calc-host/src/c_api_commands.rs:102,106`) |
| Office.js | `Workbook.getActiveCell`, `getSelectedRange`, `Worksheet.activate`, `Range.select`, `onSelectionChanged`, `WorksheetFreezePanes` | [doc] (`docs/architecture/OFFICE_JS_MAP.md`) |

The documented definitions make the dependency explicit: `Application.ActiveCell` is the active
cell "in the active window (the window on top) or in the specified window"; `Application.Selection`
is the selected object of the active window and its type depends on what is selected (a `Range`, a
shape, a chart element, or `Nothing`); `Window.RangeSelection` is the selected cells "even if a
graphic object is active or selected" [doc]. So the application's view members are derived from the
active window, and a window holds them.

### 1.2 Which state lives where

Derived from the documented members [doc] and from where the file format stores them [ECMA]: the
workbook has one `workbookView` per window, and each sheet has one `sheetView` per `workbookView`
(attribute `workbookViewId`), holding that window's selection, active cell, panes, top-left cell,
zoom and display flags for that sheet.

| Scope | State | Source |
|---|---|---|
| **Application** | the open workbooks; the window order (which window is active); `ScreenUpdating`, `EnableEvents`, `DisplayAlerts`, `Interactive`, `StatusBar`, `Cursor`, `CutCopyMode` (the marked copy or cut), `Calculation`, `Iteration`, `MaxIterations`, `MaxChange`, `CalculationState`, `Visible`, `UserControl`, `Ready` (not in cell edit mode); the undo list (`Undo` cancels "the last user-interface action"); open dialogs | [doc]; that calculation settings are application-wide in the object model while the file stores them per workbook (`calcPr`) is [doc]+[ECMA]; how Excel picks them when several workbooks open is [open] |
| **Window** | which workbook it shows; its active sheet (`workbookView/@activeTab`); selected sheets (group); `WindowState`, `Visible` (`@visibility`), caption, position and size; `DisplayWorkbookTabs`, `DisplayHorizontalScrollBar`, `DisplayVerticalScrollBar` (`@showSheetTabs`, `@showHorizontalScroll`, `@showVerticalScroll`) | [doc], [ECMA] |
| **Window × sheet** | selection and active cell (`sheetView/selection/@activeCell`, `@sqref`, `@pane`); scroll position (`@topLeftCell`, `pane/@topLeftCell`); panes, freeze and split (`pane/@xSplit`, `@ySplit`, `@state`); zoom (`@zoomScale`); `DisplayGridlines`, `DisplayHeadings`, `DisplayFormulas`, `DisplayZeros`, `DisplayOutline`; view mode (`@view`) | [ECMA]; the object model exposes these on `Window` for its active sheet [doc] |
| **Workbook** | its windows; sheets, names, styles; calculation settings as saved; `Saved`, `ReadOnly` | [doc], [ECMA] |
| **Sheet** | visibility (visible, hidden, very hidden: per sheet, not per window); `ScrollArea`, `EnableSelection`, protection, tab colour | [doc], [ECMA] |
| **Invocation** | `Application.Caller`, `ThisCell` (per worksheet-function call) | [doc] |

Two consequences matter for the design:

- **Each sheet remembers its own selection, per window.** A sheet that is not active keeps the
  selection and scroll position its `sheetView` holds, and shows them again when activated
  [ECMA]. DNA Calc already models the per-sheet memory for its one window
  (`crates/calc-host/src/session.rs:485-487`, used by `Worksheet.Activate` in
  `crates/calc-host/src/automation/select.rs:247-270`).
- **Two windows on one workbook have two active cells.** `Workbook.NewWindow` creates a second
  window with its own selection, scroll and zoom per sheet [doc], [ECMA]. Anything that models
  "the selection" as one value per workbook cannot express this.

### 1.3 Hidden and automated Excel still has windows

`Application.Visible = False` hides the application; workbooks still have windows (each with its own
`Visible`), and the view members keep working [doc]. This repository has a recorded answer: in an
owned hidden Excel session (Excel 16.0.20527), worksheet functions reading `ActiveSheet`,
`Selection`, `ActiveCell` and `ActiveWindow` got the user's sheet and selection (`$B$2:$C$3`,
`$B$2`, a `Window`), not the caller's, and writing to them failed with 1004
(`crates/calc-xll-reference/fixture/vba/active-objects-measured.json`, dc-0f1k.12) [rec]. The Excel
service records the application flags per job as application state
(`baseline_before`: `Visible`, `ScreenUpdating`, `EnableEvents`, `Interactive`, `DisplayAlerts`,
`StatusBar`, `CutCopyMode`, `Calculation` in
`crates/calc-engine/tests/fixtures/excel-calc-probes/P06/*/receipt.json`) [rec].

So a headless DNA Calc (the hosting API, `dnacalc`, the xtask harness) needs windows and a
selection exactly as much as the desktop does. They are part of the engine's Excel model, not of
the user interface.

### 1.4 Behaviour that depends on view state

- **Events.** `SelectionChange`, `SheetSelectionChange`, `Activate`/`Deactivate`,
  `SheetActivate`/`SheetDeactivate`, `WindowActivate`/`WindowDeactivate`/`WindowResize` are raised
  by view changes from any source, a click or `Range.Select` [doc].
- **Commands on the selection.** `xlcFormula` and `xlcClear` without a reference act on the
  selection [doc]; `Selection.Value = ...` in VBA; Ctrl+Enter in the UI.
- **Worksheet functions.** A VBA function reads the user's `ActiveSheet` and `Selection` [rec, above].
  CUBE functions stay `#GETTING_DATA` while `ScreenUpdating` is off
  (`crates/calc-func/src/cube.rs:7-8`, measured 2026-11-07) [rec].
- **Admission.** `Interactive = False` blocks keyboard and mouse input [doc]; `Ready` is False while
  a cell is being edited [doc]. Whether COM calls are rejected during cell edit mode is [open]
  (commonly reported, not recorded here). Marshaled COM calls during calculation get
  `RPC_E_CALL_REJECTED` (`docs/architecture/OBJECT_MODEL.md` section 9, X19 `COM_STA2`) [rec].
- **Undo.** `Undo` and `OnUndo` describe a user-interface undo list [doc]. Whether an automation
  write empties it, and whether the list is per application or per workbook, are [open].
- **Defaults.** `DisplayAlerts` set to False is set back to True when the code finishes, unless the
  code runs cross-process [doc]. `StatusBar` returns False while Excel controls the status bar and
  is restored by assigning False [doc]. Whether `ScreenUpdating` is restored at the end of a macro
  is [open].

### 1.5 What is left as "UI only"

After 1.1-1.4, what no Excel interface can observe is: pixels, layout, fonts and rendering, hover,
focus inside the page's own controls, the text of a cell draft while it is typed, IME composition,
drag and selection previews before the button is released, animation and sub-cell scroll offsets,
ribbon and panel layout, themes and keymaps, and which DNA Calc view (Classic, Notebook, Model map,
Inspector, App) is on stage. That is the skin's own state. Everything in 1.2 is shared.

Two borderline items are shared in part: whether an edit is in progress (it is visible as `Ready`
and through admission, so the runtime must know an edit started and ended, while the draft text
stays in the page), and the marching-ants marquee of a copy (`CutCopyMode` is application state; its
drawing is UI).

---

## 2. Inventory: where the shared state lives today

### 2.1 The crates involved

| Crate | Role today |
|---|---|
| `calc-host` (`crates/calc-host`) | `HostSession`: the workbook, history, selection, subscriptions, events (`src/session.rs:477-500`); `HostRuntime`: the open workbooks and the active workbook (`src/automation/books.rs:97-125`); `WorkbookAutomation`: the workbook object-model profile (`src/automation.rs:236-278`); `SkinIntent`, `HostDelta`, `SessionCommand` |
| `calc-session-types` | neutral types both sides name: grid addresses, print, history entries, `Origin`, and the skin-contract `Selection` (`src/target.rs:82-88`) (dc-nm4hb) |
| `calc-object-model` | descriptor, `ObjectModel`, `ValuesOnly` profile |
| `calc-host-vba` | VBA projects for DNA Calc: its own `WorkbookAutomation` per project (`src/lib.rs:586-588`), the `BookFactory` for `Workbooks.Open` (`src/book.rs:162-200, 306`), view verbs (`ViewRequest`, from `calc-skin`) |
| `calc-skin` | the skin wire contract: `WorkbookPort`, `Operation`, `Event::Selection`, frames (`src/workbook.rs:1265-1363`) |
| `calc-skin-host` | serves `calc-skin` over one `HostSession` it owns by value (`src/lib.rs:91-117, 404-457`) |
| `dna-skin-runtime`, `dna-shell`, `dna-grid`, `dna-view-*`, `dna-kit` | the new page: client state machine, shell, views |
| `apps/dna-calc`, `dna-calc-model`, `dna-calc-protocol`, `dna-calc-worker` | the legacy page, its wire (72 intents, `dna-calc-model/src/projection.rs`) and the worker `Server` that owns one `Workbook` (`dna-calc-worker/src/workbook.rs:223-260`) |
| `apps/dna-calc-preview`, `dna-calc-preview-worker` | the new Classic page and its browser worker (`SkinHost` over a blank session) |
| `apps/dna-calc-desktop` | the Windows executable: WebView2, add-ins, COM, the timer |
| `calc-com-host`, `calc-addin-host`, `calc-xll-host` | COM projection, add-in set, XLL C API |

### 2.2 Item by item

"Copies" counts places that hold the value, not places that read it.

| State | Excel scope | Where it lives today | Copies and how they are kept in step |
|---|---|---|---|
| **Open workbooks, ActiveWorkbook** | application | `HostRuntime.books` with `active` and an activation history (`books.rs:79-125`), one entry per `WorkbookAutomation` | The UI has one workbook per page (`Server.book`, `SkinHost.state.session`). A workbook a macro opens (`Workbooks.Open`) is a session owned by the VBA `BookFactory` (`calc-host-vba/src/book.rs:162-200`) and has no page: it is invisible. `CalculationDomain` (`calc-host/src/domain.rs:103`) is a second registry, used only by tests and the xtask harness (`tools/xtask-harness/src/compare.rs:909`) (dc-9cbv9). |
| **Windows** | application, workbook | No window entity. `ObjectKey::BookWindow(workbook)` is one window per workbook; `Windows.Count` is the number of open books (`automation/window.rs:1-9, 131-140`). No `NewWindow`. | `WindowState` and `Caption` live in `WorkbookAutomation` maps (`automation.rs:264-269`), invisible to any UI and to the other `WorkbookAutomation` instance (below). |
| **Active sheet** | window | Derived: the selection's sheet, else the loaded file's active sheet, else the first (`automation/select.rs:84-92`) | XLL host: `AddinHost::set_active_sheet` / `bind_sheet` (`calc-addin-host/src/host.rs:475`; `apps/dna-calc-desktop/src/main.rs:224-225`), refreshed through `context_changed` (`app.rs:740-743`). At save the legacy page sends its own `active_sheet` (below). |
| **Selection, ActiveCell** | window × sheet | `HostSession.selection: calc_value::Selection` (active cell + areas, `calc-value/src/grid.rs:274-280`; `session.rs:484`) | (1) `calc-skin-host` `State.selection` plus `selection_seq`, `selection_cause` and `object_selection` (a selected chart or shape) (`calc-skin-host/src/lib.rs:93-98`), refreshed by comparing with the session after each call it routes (`with_session`, `lib.rs:543-559`; macros, `macros.rs:200-204`). (2) The new page's confirmed and optimistic (`shown_selection`) copies (`dna-skin-runtime/src/workbook.rs:11-12`), reconciled by `ClientEcho { client_seq }` versus `Macro`/`History` causes. (3) `WorkbookAutomation`'s snapshot `active` (`automation.rs:~700`), refreshed by `context_changed` on every object-model access. (4) `HostState.user_view` for evaluation, one cell only (`session.rs:2794`, `calc-func/src/udf.rs:416-427`). (5) The legacy page's own grid selection, read back from each intent's `Outcome.selection` (`dna-calc-model/src/projection.rs:1579-1580`); the legacy wire has no selection event (`projection.rs:2205-2243`), and a command made against a stale selection is refused (`dna-calc-worker/src/server.rs:793`). |
| **Selection of an object** (chart, shape) | window | only `calc-skin-host` `object_selection` | `Application.Selection` returns the cell range while the user has a chart selected (`automation.rs:1141-1158`), where Excel returns the object [doc]. |
| **Selection type** | window | `calc_value::Selection` (no sequence, no group, no item) in the session; `calc_session_types::Selection` (sequence, `SourceRef`, group, presentation item) on the wire | Two types; `calc-skin-host` converts (`lib.rs:146-160`). Sheet groups are refused on both routes (`Worksheet.Select Replace:=False`, `select.rs:271-287`; `grouped`, `calc-skin-host/src/lib.rs:715-720`). |
| **Per-sheet remembered selection** | window × sheet | `HostSession.sheet_selections` (`session.rs:487`) | One copy; one window implied. |
| **Merged-cell expansion of a selection** | window | the legacy worker expands a click into merged areas (`dna-calc-worker/src/server.rs:3770-3805`) | Not applied on the object-model route or the new skin route. Excel's rule for `Range.Select` inside a merge is [open]. |
| **Scroll position** (ScrollRow/ScrollColumn, top-left) | window × sheet | object model: `HostState.sheet_view_overrides[sheet].top_left` (`automation/window.rs:409-430`), seeded from the file | The new page scrolls in the DOM (`apps/dna-grid/src/lib.rs`, `paging.rs`) and never reports it; skin decision 14 keeps scroll in local storage (`docs/design/front-end/SKIN_ARCHITECTURE.md` section 2, row 14). The legacy page sends its pane scroll at save (`SaveWindow`, `projection.rs:1589-1613`). `Application.Goto(..., Scroll)` is "read and ignored" because DNA Calc has no window to scroll (`select.rs:294-297`). Three unconnected copies. |
| **Zoom** | window × sheet | `sheet_view_overrides[sheet].zoom` via `set_sheet_zoom` (bumps the view revision, `state.rs:1364-1373`) | Shared: the skin's `StepWorksheetZoom` (`calc-skin-host/src/lib.rs:1102`) and `Window.Zoom` (`window.rs:396-405`) write the same field; the skin reads it back in `Geometry` (`calc-skin-host/src/query.rs:1666`). The legacy page sends its own zoom at save. |
| **Freeze panes, split** | window × sheet | the authored model (`WorkbookCommand::FreezePanes`, an undoable edit, `window.rs:509-540`) | Shared by both routes; recorded as a model change and an undo step, while Excel files it in `sheetView` [ECMA]. Whether freezing is undoable in Excel is [open]. |
| **Display flags** | window × sheet / window | worksheet flags in `sheet_view_overrides`; gridlines and formulas through `set_sheet_grid_lines`/`set_sheet_formulas` (shared with the skin's toggles, `session.rs:529-549`); headings, zeros, outline written straight into the overrides without a view-revision bump (`window.rs:477-488`); window-level flags in `WorkbookAutomation.window_views` (`window.rs:31-35, 490-504`) | The window-level flags are invisible to the UI. |
| **Sheet view mode** (normal, page break, page layout) | window × sheet | only the legacy page, sent at save (`sheet_view_modes`, `server.rs:4236-4250`) | No object-model member (`Window.View`) yet. |
| **ScreenUpdating** | application | `WorkbookAutomation.screen_updating` (`automation.rs:246`) and `HostSession.screen_updating` (`session.rs:497`) | The member writes both (`application.rs:748-762`); `context_changed` copies the automation's value into the session (`automation.rs:679-683`). `calc-skin-host` withholds frames while it is off (`lib.rs:1201`); the legacy worker ignores it. Per workbook, not per application. |
| **StatusBar, DisplayAlerts** | application | `WorkbookAutomation` fields (`automation.rs:249-252`) | No UI reads them (no match in `calc-skin*`, `dna-shell`, `dna-skin-runtime`, `dna-calc-worker`). `DisplayAlerts` is not reset at the end of a run. SKIN_ARCHITECTURE section 13 says `Application.StatusBar` shares the session's live state; the code does not. |
| **EnableEvents** | application | per session: `workbook_events_switch()` (`Rc<Cell<bool>>`); `HostRuntime.opener_events` for a workbook a macro opens (`books.rs:103-110`) | `RECALC_CONTRACT.md` notes the switch belongs to the workbook session rather than the application. The desktop shares the session's switch with the COM `ApplicationHost` (`OBJECT_MODEL.md` section 11). |
| **Interactive, Ready (edit mode)** | application | not modelled (`Interactive` refuses, `calc-host/tests/automation.rs:17873`) | The page's `InputMode` (`Ready`/`Enter`/`Edit`/`Point`, `dna-skin-runtime`) is never told to the host. |
| **CutCopyMode, the marked copy** | application | object model: `WorkbookAutomation.clipboard` (`automation.rs:261`, `application.rs:778-815`) | The skin's copy is a separate `Local.copied` per connection (`calc-skin-host/src/lib.rs:569-571`); the legacy worker keeps a third, its copy snapshots (`dna-calc-worker/src/server.rs`, `snapshots`, `next_clip`). A user's Ctrl+C is not `CutCopyMode` to a macro, and a macro's `Range.Copy` is not on the page. |
| **Calculation mode, CalculationState** | application | `HostState` per session (`SessionCommand::SetCalcMode`) | Per workbook. |
| **Undo history** | application [open] | `HostSession.history` per session; each step stores the selection before and after (`calc-host/src/history.rs:163-172`) | Automation writes through `execute` become ordinary undo steps. Macro runs are grouped into one irreversible entry only on the new skin route (`calc-skin-host/src/macros.rs:185`); the legacy route records each VBA write as its own step (SKIN_ARCHITECTURE 17.1). No `Application.Undo` or `OnUndo`. |
| **Dialogs** (MsgBox, InputBox, file pickers) | application | headless: answers supplied in advance (`calc-vba/src/dialog.rs`, a scoped thread-local); desktop pickers through `calc_vba::dialog` | No route from a running macro to the new page's UI and back. |
| **DNA Calc views and panels** | (not Excel) | page state; view documents in the view part (`urn:dnacalc:views:v1`); macro view verbs emit `ViewRequest` (`calc-skin/src/macros.rs`) | `calc-host-vba` depends on `calc-skin` only for `ViewRequest` (dc-nm4hb commit `a65002cdc`). |

### 2.3 Two object models for one workbook

In the desktop's legacy app mode there are two `WorkbookAutomation` instances for one open
workbook: the one the desktop binds into the COM projection
(`apps/dna-calc-desktop/src/automation.rs:188-189`, reaching the session through the page's
`Server`, `automation.rs:13-16`) and the one `calc-host-vba` builds for the workbook's VBA project
(`crates/calc-host-vba/src/lib.rs:586-588`). Each holds its own `ScreenUpdating`, `StatusBar`,
`DisplayAlerts`, clipboard, `Find` settings, last `Goto`, window states and captions
(`automation.rs:244-277`). A macro that sets `Application.StatusBar` and a COM client that reads it
talk to different objects. Only the VBA one registers with the `HostRuntime`
(`calc-host-vba/src/lib.rs:589`); the desktop's does not call `register`. The VBA one's
`AutomationHost` cannot reach the session outside an event or invocation at all
(`calc-host-vba/src/lib.rs:160-169`).

### 2.4 Two traces

**A macro or COM client calls `Range("B2").Select`.** `WorkbookAutomation::range_select`
(`select.rs:161-180`) checks the sheet is active, then calls
`session.dispatch_from(CommandIngress::Automation, SkinIntent::Select(..))` (`select.rs:94-108`;
`Select` is the one intent dc-oav0c left on `dispatch_from`). The session moves its selection
(`session.rs:2780-2806`), notifies `context_changed`, updates `user_view`, resets selection
interests, and raises `SheetDeactivate`/`SheetActivate` on a sheet switch or `SelectionChange`
otherwise (`session.rs:2726-2777`). How it reaches a UI depends on the route:

- legacy page: not pushed. The page learns it from the next intent's `Outcome.selection`, and a
  command it made before that is refused as stale (`server.rs:793`);
- new page inside `SkinHost::with_session` or a skin `RunMacro`: `update_selection(cause)` gives a
  new sequence and the next frame carries `Event::Selection { cause: Macro }`
  (`calc-skin-host/src/lib.rs:138-144, 553-555`; `macros.rs:200-204`);
- new page with a COM client on the desktop: not reached at all, because the COM object model is
  bound to the legacy `Server`'s session, not to the `SkinHost`'s (section 4.1).

**A user clicks C5.** New page: `dna-grid` gesture, `Client` updates `shown_selection` at once and
sends `select(selection, client_seq)` (`dna-skin-runtime/src/workbook.rs:35-40`);
`calc-skin-host::Connection::select` (`lib.rs:714-735`) dispatches `SkinIntent::Select` with
`CommandIngress::UserInterface`; the session raises `Worksheet_SelectionChange` through the VBA event
owner (`calc-host-vba/src/lib.rs:737-760`) and the COM observer (`automation.rs:1650-1662`) if
either is attached; the echo returns as `Event::Selection { cause: ClientEcho }`. A VBA handler that
reads `ActiveCell` gets it through `WorkbookAutomation::with_access` -> `context_changed` -> the
snapshot (`automation.rs:735-760, 1183-1191`). On the new page in the desktop today no VBA owner or
COM observer is attached to the skin's session (`app.rs:327-356`), so no event fires.

### 2.5 Statements in the existing documents that the code does not bear out

- SKIN_ARCHITECTURE section 0 item 3 and section 4.2: "Selection ... live in `HostSession` (the same
  `Selection` and `ActiveCell` that VBA and COM see)". True for one session; on the desktop the skin
  and COM have different sessions (section 4.1).
- SKIN_ARCHITECTURE section 13: `ActiveWindow` and `Application.StatusBar` "share the session's live
  state". `StatusBar` is in `WorkbookAutomation`; `ActiveWindow` is a constant per workbook.
- HOSTING_API section 3 and the guide figure: "Skin layer (SkinIntent, HostDelta: UI only)" with a
  direct line to seam 1. `SkinIntent::Select` is used by the object model (`select.rs:94-108`), and
  the session's selection feeds evaluation (`user_view`) and events. The selection is not UI only.
- `crates/calc-host/src/session_command.rs:3-7`: `Select`, `SetInterest`, `EnterSelection` and
  `RestoreMacroCheckpoint` are "the skin's". Of these only `SetInterest` (a subscription) is; the
  others are an object-model operation (`Range.Select`, `xlcSelect`, `range.select()`), a command on
  the selection (`Selection.Formula = ...`, `xlcFormula` without a reference), and a history
  operation.

---

## 3. Command routes

### 3.1 The routes

| Route | Vocabulary | Translator | Enters the session as | Ingress |
|---|---|---|---|---|
| Legacy page | `dna-calc-model` `Request`/`Intent` (72 intents) | `dna-calc-worker/src/server.rs` (about 1,200 lines of translation) | `SkinIntent` via `dispatch` | `UserInterface` |
| New page | `calc-skin` `Batch`, `Operation`, `select`, `navigate` | `calc-skin-host` (`lib.rs`, `batch.rs`) | `SkinIntent`, `dispatch_skin_edit`, `dispatch_skin_group`, and direct calls (`toggle_gridlines`, `step_worksheet_zoom`, `lib.rs:1093-1102`) | `UserInterface` |
| Object model (COM, VBA, in-process Rust) | `ObjectModel::invoke(target, Call)` | `WorkbookAutomation` handlers | `execute(SessionCommand)`; `Select` via `dispatch_from`; some members write session state directly (below) | `Automation` |
| C API commands | `xlc*` ordinals | `crates/calc-host/src/c_api_commands.rs` translates to object-model members (`Range.Select`, `Selection`, `ActiveCell`, `ScreenUpdating`) | via the object model | `Automation` |
| Office.js | batches (designed, not built: API_FACES 5.2, 7.4) | planned on the worker `Server` | via the object model | `Automation` |
| Hosting API | not built (HOSTING_API) | `calc-hosting` | `SessionCommand` via `execute` | `Automation` (dc-oav0c) |
| VBA `Application.Run` of a procedure, workbook events | CalcVBA calling the object model | `calc-host-vba` | via the object model, with the session lent (`with_event_session`) | `Automation` |

**Underneath they are one route.** Every authored change goes through
`HostSession::dispatch_with_history` (`session.rs:1337` onward): it numbers the command, links
it to the command that is running (`active_command`, so a handler's writes are children), records
the calculation source, commits through `dispatch_slice` (the one transaction point), records the
history step, delivers deltas and raises events. `execute` and `dispatch` differ only in the ingress
they record (`session.rs:1295-1309`).

**What differs by ingress** is the order of Change and automatic calculation: a user-interface
write raises Change after commit and before calculation (a DNA Calc policy pending UI recordings),
an automation write calculates synchronously to the end and then raises Change, because recorded
COM traces show that order (P22, Excel 20527) (`session.rs:2407-2450`;
`docs/architecture/RECALC_CONTRACT.md`, paragraph on UI ingress) [rec]. Ingress is therefore a real
property of a command, not a label.

### 3.2 Effects of one command, in order

For an authored write (`session.rs:2380-2450, 2669-2722`):

1. log record with sequence and parent;
2. commit (`dispatch_slice`), reference tracker updated, deltas delivered to subscriptions
   (`DeltaCause::Committed`);
3. history step recorded with selection before and after;
4. user-interface ingress: Change events (sheet, then workbook) through the VBA owner and observers;
5. automatic calculation unless Manual (synchronous to the end for automation ingress), deltas for
   each publication, then Calculate events and AfterCalculate;
6. automation ingress: Change events, or a recorded refusal if calculation did not finish;
7. the skin host then records the touch, and the next frame carries updates and events, unless
   `ScreenUpdating` is off during a macro (`calc-skin-host/src/lib.rs:1198-1210`).

For a selection change: state moved, `context_changed`, selection interests reset, then
Activate/Deactivate or SelectionChange (`session.rs:2726-2806`). Selection changes are logged but
are not undo steps; undo restores the selection of the step it undoes.

Event handlers run inside the command with the session lent to them
(`automation.rs:154, 540-565`). A handler that writes or selects starts a nested command (a child
record); a handler that selects inside `SelectionChange` raises a nested `SelectionChange`, guarded
only by `EnableEvents`, as in Excel [doc].

### 3.3 Writes that bypass the commit point

Some object-model members change session state without a command, so they have no log record, no
receipt and no undo step: `Window.Zoom` (`window.rs:396-405`), `ScrollRow`/`ScrollColumn`
(`window.rs:409-430`, no view-revision bump), the worksheet display flags (`window.rs:466-488`),
`ScreenUpdating` (`application.rs:748-762`). The skin's gridline, formula and zoom toggles call the
same setters directly (`calc-skin-host/src/lib.rs:1093-1102`). This is consistent with Excel, where
view changes are not undoable [open, to confirm], but it means view changes are invisible to
replay and to the change feed unless a revision is bumped. View changes need their own command
group with receipts (section 5.4).

### 3.4 Where the recent and held work stands

| Bead | Landed or proposed | Assessment against this document |
|---|---|---|
| dc-nm4hb (closed) | `HostRuntime` owns open workbooks and identities (`4a176abd2`); `SessionCommand` and `execute` (`cd83fb822`); public `advance`, `random_seed`, `set_random_seed` (`56f81ef90`); `calc-session-types`, `calc-host` without `calc-skin`, architecture rule (`a65002cdc`) | Stands. The runtime is the right owner for the book registry and should grow to own windows and application state (section 5). `calc-session-types` is the right home for neutral view types too. |
| dc-oav0c (closed) | automation commits through `execute(SessionCommand)` (`3b47ea41e`) | Stands for writes. `Select` stayed on `dispatch_from(SkinIntent)`; that is the symptom of the missing view command group, not a leftover. |
| dc-jq042 (held) | move ~90 UI-ingress `dispatch(SkinIntent)` callers to `SessionCommand`, then move `SkinIntent` to `calc-skin-host` | Partly right. Callers that need an ingress-neutral helper: yes. Moving `SkinIntent` out of `calc-host`: only after `Select`, `EnterSelection` and `RestoreMacroCheckpoint` have runtime commands of their own and the intent log stores those (the log stores `SkinIntent` today, `session.rs:344`). |
| dc-9cbv9 (held) | one book registry (`CalculationDomain` and the VBA `BookFactory`/`Books`) | Needed, and wider: the registry should be the runtime's list of workbooks and windows, and the question "who owns a session while its macro runs" is answered in section 5.6. |
| dc-87f1t (held) | replace scoped thread-locals (`FILES`, `EVENT_SESSION`, `ACTIVE`) | Unchanged by this document; the context handle it needs is the runtime handle of section 5. Blocked on a CalcVBA callback context. |

---

## 4. Construction today

### 4.1 `dna-calc-desktop` (app mode)

`apps/dna-calc-desktop/src/app.rs::run` (line 941 onward):

1. Parse options; process preparation (`calc_addin_host::prepare_process`, `main.rs`).
2. `Shell::new("DNA Calc")`: the XLMAIN/XLDESK/EXCEL7 window chain (`app.rs:967`).
3. A provisional legacy `Server::new()` (`app.rs:1002`) with fetch and import routes, in an
   `Rc<RefCell<Server>>` (`app.rs:1012`).
4. `AddinHost::new(&shell, ..)` (`app.rs:1031`): XLL host and a COM projection bound to `ValuesOnly`.
5. `bind_automation(&set, &server)` (`app.rs:31-48, 1039`): a `WorkbookAutomation` over
   `SessionAccess::Server(weak server)` (`automation.rs:13-16, 188`), bound into the projection; its
   `AutomationObserver` set on the server.
6. WebView2 created, page assets served, `ThreadTimer` at 8 ms drives calculation, RTD and native
   returns (`app.rs:1149-1165`).
7. When the legacy page says `hello`, **a new `Server` replaces the provisional one**
   (`app.rs:419-452`): "A page that loads starts its own worker, as in a browser: a new server". The
   observer, macro policy, routes and user functions are copied onto it. Only then is out-of-process
   COM published, "when COM callers can use the same workbook the page will use"
   (`app.rs:437-447`).
8. When the new page says `hello:skin-v1`, `open_skin_primary` opens **another** `HostSession` and
   wraps it in a `WireSession` (`app.rs:327-356, 398-417`). That session gets fetch, import, RTD and
   user functions, but no `WorkbookAutomation`, no event observer, no macro policy. COM, XLL commands
   and the add-ins stay bound to the legacy `Server`'s session.

So in app mode the page owns the session: a page reload replaces the workbook, COM is published only
after a page exists, and the new page's session is invisible to COM.

### 4.2 `dna-calc-desktop --engine`

`main.rs:191-230`: shell, `AddinHost::new`, macro policy, `engine::open` (session first, "as in
Excel"), the session in `Rc<RefCell<HostSession>>`, `bind_automation(SessionAccess::Session)`, the
observer set on the session, sheets bound to the XLL host, add-ins loaded, cases run. This is the
closest existing thing to a correct composition root: session first, object model bound to it, UI
absent.

### 4.3 The browser

- Legacy: the page starts a Web Worker; `worker.rs::make_worker_server` builds a `Server`
  (`dna-calc-worker/src/worker.rs:65-70`), which builds a blank `Workbook` (`server.rs:473-503`).
  VBA, when enabled, installs `calc-host-vba`'s application factory and its own `WorkbookAutomation`
  (`workbook.rs:695-707`). No COM, no XLL.
- New Classic preview: `dna-calc-preview-worker` opens a blank session, wraps it in a `SkinHost`,
  connects one `Origin::User { view: "classic" }` connection and runs calculation slices on
  `setTimeout(0)` (`apps/dna-calc-preview-worker/src/bin/dna-calc-preview-worker-web.rs:89-110`).
  Macros run through the skin host's own `calc-host-vba` project (`calc-skin-host/src/macros.rs`).

### 4.4 DNA Calc - Formula Explorer

`dna-onecalc-desktop` (`main.rs:133-152`, `app.rs:948` onward): shell, `dna_onecalc::Session`,
`AddinHost::with_profile(.., ValuesOnly)`. With `--transport surrogate` the session and its add-ins
run in a second process (`app.rs:70-73, 642-664`; ADDIN_SURROGATE Stage 3). Level 0 has no
`calc-host` and no workbook; its `ActiveSheet` and `Selection` answers come from its own scratch view
through `UserView` (dc-0f1k.12, `docs/architecture/ONECALC_ADDINS.md`).

### 4.5 `dnacalc` CLI and `dnacalc serve`

- CLI: `apps/dnacalc/src/session.rs:32-147`: `HostSession::open` with stated calc mode and locale,
  clock, formula policy, file location, default and current directory, mounts (non-Windows), and the
  file's VBA project under the macro level. No windows beyond the session's selection; no
  `WorkbookAutomation` unless a VBA project loads.
- `serve`: one thread per WebSocket; each channel is a legacy `Server` or a skin `WireSession` over a
  blank session (`serve.rs:372-410`).

### 4.6 The xtask harness

Six hand-built open paths (HOSTING_API section 7), including the only user of `CalculationDomain`
(`tools/xtask-harness/src/compare.rs:909`).

### 4.7 Out-of-process COM (API_FACES 3.3, rule of 2026-12-01)

`--automation` or `-Embedding` puts the desktop into app mode (`main.rs:76-82`) and publishes
`LocalAutomation` (ROT and class factory) after the first page `hello` (`app.rs:439-447`). There is
no window-less start: a COM client that starts DNA Calc hidden still waits for a page to create the
workbook session. API_FACES 3.3 item 4 already lists the hidden `-Embedding` lifetime as open.

### 4.8 What is wrong with this order

1. The session is created by, and lives inside, the UI's worker object. The object model, COM and
   the add-ins reach it through the page's `Server` (`SessionAccess::Server`).
2. Two UIs (legacy and new) on one desktop process have two sessions; only one has an object model.
3. Two `WorkbookAutomation` instances per workbook, each with application state (2.3).
4. A macro's `Workbooks.Open` creates a workbook no UI can show.
5. The composition is repeated in at least six places (desktop app, desktop engine, browser worker,
   preview worker, CLI, serve, harness), each wiring routes, clock, user functions, policy and events
   by hand (HOSTING_API section 3, seam 2).

### 4.9 Target construction

One composition root per executable, in this order. Names are provisional.

1. **Configuration.** `HostConfig` from arguments and settings: macro level, OS persona, mounts,
   clock, locale, seed, class table, add-in list, `Application.Visible` (false for `-Embedding`,
   headless and the hosting API) (HOSTING_API M2).
2. **Runtime.** `HostRuntime::new(config)`: the application. It owns the workbooks (sessions), the
   windows and their order, the application state of 1.2, the event switch, the policy and audit
   sink, the user-function layers, the clipboard mark, and the one command entry and change feed
   (section 5).
3. **Object model.** `runtime.object_model()`: one `WorkbookAutomation` per runtime (or per
   workbook with every application-level field moved into the runtime; either way one copy of each
   value). Every face gets this instance: the COM projection (`Projection::bind_model`), the C API
   command translator, VBA projects (as the injected `Application`, `ActiveWorkbook`, `ActiveSheet`,
   `ActiveWindow`, `Selection` of CODE_EXECUTION_POLICY 4.4), the Office.js executor, the hosting
   API's COM handoff.
4. **Native faces** (desktop only): shell, `AddinHost` given the runtime (shell-free when headless,
   HOSTING_API M2), `LocalAutomation` published at once, not after a page.
5. **Workbooks.** `runtime.open(bytes, origin)` or `runtime.add()`: a session and one window per
   workbook (seeded from `workbookView`/`sheetView`), the VBA project under the policy,
   `Workbook_Open`. A workbook a macro opens goes through the same call and gets a window too.
6. **Skin serving**, only when there is a UI: `SkinHost::new(runtime)`; each page connection is
   `connect(window, origin, policy)`. A page reload reconnects to the existing window; it never
   creates a workbook. `New window` in the UI is `runtime.new_window(workbook)` and a second
   connection on it.
7. **Owner loop.** One owner thread runs the message pump (desktop STA), a timer or `setTimeout`
   (browser) or the caller (hosting API), and calls `runtime.advance(budget)`.

### 4.10 What a skin receives and may call

The page gets a `calc-skin` connection and nothing else (unchanged from SKIN_ARCHITECTURE section 20
item 7). On the host side, `calc-skin-host` receives `Rc<HostRuntime>` and a `WindowId` per
connection, not a `HostSession` by value. It may:

- run runtime commands with `Actor { origin: User { view }, ingress: UserInterface, window }`;
- read through queries and subscribe to the change feed (cells, geometry, window, application
  status, history, events);
- report UI facts the runtime needs: edit mode started and ended (for `Ready` and admission), the
  visible extent of the grid (for `VisibleRange` and calculation priority, which subscriptions
  already give: `session.rs:2700-2704`).

It may not hold a second copy of any shared state except as a sequence-checked cache (the optimistic
selection is one), call the object model, or reach a session around the runtime.

---

## 5. Proposed layering

### 5.1 The principle

Seam 1 is "no user interface", not "no view". Excel's object model is the reference for what is
view state (section 1); all of it moves below the faces, once, and every face translates onto it.
The skin keeps only the state of 1.5.

### 5.2 Layers

```text
 UI           DNA Calc pages (desktop WebView2, browser, dnacalc serve): dna-shell, dna-view-*,
              dna-grid, dna-kit, dna-skin-runtime::Client
              holds UI-only state: drafts, IME, hover, previews, pixels, layout, stage view,
              optimistic caches (sequence-checked)
                     | calc-skin wire (Worker, WebView2, WebSocket, in-process, surrogate pipe)
 faces        calc-skin-host     object-model faces            hosting face
 (translate)  (skin face)        COM | C API xlc | Office.js   calc-hosting (+ C ABI,
                                 | VBA (calc-host-vba)          Python, .NET)
                     \                   |                       /
                      \     calc-object-model + WorkbookAutomation (member semantics)
                       \                 |                     /
 seam 2       HostRuntime (the application): workbooks, WINDOWS, application state, policy,
              user functions, clipboard mark, ONE command entry execute(Actor, Command),
              ONE change feed, event fan-out
 seam 1       HostSession per workbook (no UI): authored model, calculation, history,
              per-window-per-sheet view state, events, bulk I/O
 engine       calc-engine, calc-doc-model, calc-fml, calc-func, calc-doc, CalcVBA
```

```mermaid
flowchart TD
    subgraph UI["UI (UI-only state)"]
        PAGE["DNA Calc pages: shell, views, grid, Client"]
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
    OM["calc-object-model + WorkbookAutomation (member semantics)"]
    subgraph RT["Seam 2: HostRuntime (the application)"]
        CMD["execute(Actor, Command) and the change feed"]
        WIN["Windows: active sheet, selection, scroll, zoom, panes, flags"]
        APP["Application state: ScreenUpdating, EnableEvents, StatusBar, Interactive, Ready, CutCopyMode, Calculation"]
        REG["Workbooks, policy, user functions, audit"]
    end
    SES["Seam 1: HostSession per workbook (no UI)"]
    ENG["Engine"]
    PAGE -- "calc-skin wire" --> SKIN
    XL --> OMF
    EMB --> HOST
    OMF --> OM
    HOST --> OM
    HOST --> CMD
    SKIN --> CMD
    OM --> CMD
    CMD --> WIN
    CMD --> APP
    CMD --> REG
    CMD --> SES
    SES --> ENG
```

The dashed line of the old figure (skin straight to seam 1) is gone: the skin talks to the runtime,
through the same entry as the object model.

### 5.3 Where view state lives

| State | Owner | Notes |
|---|---|---|
| Window list and order, `ActiveWindow`, `ActiveWorkbook` | `HostRuntime` | the order is application state; a window belongs to one workbook |
| Window: workbook, active sheet, selected sheets, state, visibility, caption, window-level display flags | `HostRuntime` window record, saved into the workbook's `workbookView` | `Window.Visible` separate from `Application.Visible` |
| Window × sheet: selection (areas, active cell, active pane), scroll top-left per pane, zoom, freeze/split, display flags, view mode | the workbook's `HostSession`, keyed by `(WindowId, SheetId)`, seeded from and saved to `sheetView` | replaces `HostSession.selection`, `sheet_selections`, `sheet_view_overrides`, the automation's `window_views`, and the legacy page's `SaveWindow` |
| Object selection (chart, shape) | the window × sheet record (a selection is cells or objects, as Excel's `Selection` is) | replaces `calc-skin-host` `object_selection` |
| Application flags (1.2) | `HostRuntime` | replaces the per-instance fields of `WorkbookAutomation` and the per-session `ScreenUpdating` and event switch |
| Edit mode (`Ready`) | `HostRuntime`, set by the skin face | the draft text stays in the page |
| The evaluator's user view | derived from the active window at the start of a calculation slice | replaces `HostState.user_view`; must allow a multi-area selection, since the recorded answer has one (`$B$2:$C$3`) |

Splitting window records between the runtime and the session keeps saving simple (a session saves
its own windows' sheet views) and closing simple (closing a workbook closes its windows). Whether the
window × sheet records should instead sit entirely in the runtime is open (G3).

### 5.4 One command route

One entry, `HostRuntime::execute(actor, command)`, with three command groups. Names are provisional.

- `SessionCommand` (exists): edits, entries, structure, calculation and modes, undo and redo, for one
  workbook.
- `ViewCommand` (new): `Select { window, selection }`, `ActivateSheet`, `ActivateWindow`, `Scroll`,
  `Zoom`, `Freeze`/`Split`, `SetDisplayFlag`, `SetViewMode`, `NewWindow`, `CloseWindow`,
  `SetWindowState`. Each returns a receipt, bumps the view revision, is logged, raises the view
  events (SelectionChange, Activate, WindowActivate), and is not an undo step unless Excel's is
  [open].
- `AppCommand` (new): `SetScreenUpdating`, `SetEnableEvents`, `SetStatusBar`, `SetDisplayAlerts`,
  `SetInteractive`, `BeginEdit`/`EndEdit` (Ready), `MarkCopy`/`ClearMark`, `RunMacro`,
  `RestoreMacroCheckpoint`, `OpenWorkbook`, `CloseWorkbook`.

`Actor` carries `origin` (user and view, macro run, COM client, agent, embedder), `ingress` (the P22
ordering, section 3.1), and the window a selection-relative command resolves against.
`EnterSelection` becomes `SessionCommand::EnterAcross { window, text }` resolved against that
window's selection at execution.

Each face is a translation onto this:

| Face | Translation |
|---|---|
| Skin | `select` -> `ViewCommand::Select`; `Batch` -> `SessionCommand`s; `Operation::ToggleGridlines` -> `ViewCommand::SetDisplayFlag`; `RunMacro` -> `AppCommand::RunMacro`; `SetInterest`/`watch` -> change-feed subscriptions (not commands). `SkinIntent` survives only as `calc-skin-host`'s internal name for these, or disappears. |
| Object model | `Range.Select` -> `ViewCommand::Select`; `Window.Zoom` put -> `ViewCommand::Zoom`; `Application.StatusBar` put -> `AppCommand::SetStatusBar`; `Range.Value2` put -> `SessionCommand`; reads read runtime state, never a snapshot copy. |
| C API | as today, through the object model (`c_api_commands.rs`). |
| Office.js | batches through the object model; `onSelectionChanged` from the change feed. |
| Hosting API | `SessionCommand` and bulk I/O directly; view and application commands available, never required. |

The object model is not layered on the skin, and the skin is not layered on the object model. The
object model has Excel's surface (Variants, 1004s, COM identities); the skin needs previews, budgets,
provenance and frames. Both sit on `execute`.

### 5.5 The change feed

One feed per runtime, filtered per subscriber: cell deltas (today's `HostDelta`), geometry and view
revisions, window and selection changes with cause, application status (StatusBar text,
calculation state, ScreenUpdating), history entries, presentation requests (today's `ViewRequest`,
moved out of `calc-skin` into `calc-session-types`), dialog requests from running code, and the
Office.js events. `calc-skin-host` turns it into frames and withholds view frames while
`ScreenUpdating` is off (SKIN_ARCHITECTURE 4.6); the Office.js face turns it into asynchronous events
after the synchronous handlers (API_FACES 5.4).

### 5.6 What the skin and the object model share (objection 1)

They share: the window model (5.3), the application state (5.3), the command entry and its ordering
rules (5.4), the history (one list, origins recorded), the event fan-out (a user's click and a
macro's `Select` raise the same SelectionChange), and the change feed. They do not share code paths
above the runtime, and neither calls the other. The skin's optimistic selection is a cache with a
sequence number; the runtime's value is the truth. A DNA Calc view that is not the grid (Notebook,
Model map) still shows a window: `ActiveCell` is the grid selection of that window, and a view's own
item selection is the `item` of `calc_session_types::Selection`, outside Excel's model.

Who owns a session while its macro runs (dc-9cbv9): the runtime owns every session for its whole
life. A running command borrows the session it targets; a nested call into another workbook borrows
that one through the runtime; a call into the workbook that is already borrowed further up uses the
existing loan (today's `Frame`/`outer`, `automation.rs:134-165`). Nothing else holds a session by
value: not `Server`, not `SkinHost`, not the VBA `BookFactory`.

### 5.7 How the application is constructed (objection 2)

Section 4.9: the runtime first, then the object model and native faces bound to it, then
workbooks and windows, then, only if there is a UI, the skin face, whose connections attach to
windows. A UI is an optional observer and commander of a running application, exactly as Excel's
window is for a hidden Excel that a COM client made visible.

---

## 6. Cross-cutting concerns

- **Threading and the COM STA.** `HostSession` and the runtime are `!Send`; one owner thread. On the
  desktop it is the STA that pumps WebView2, COM and the add-ins (SKIN_ARCHITECTURE 17.8). Today a
  COM call that finds the session borrowed gets a typed "Automation session is busy" refusal
  (`automation.rs:127-129`); Excel's recorded answer for a marshaled call during calculation is
  `RPC_E_CALL_REJECTED` [rec], which needs the `IMessageFilter` of API_FACES 3.3 item 3, driven by
  the runtime's busy and edit-mode state. Whether user input is processed while a macro runs is
  decided by the owner loop: today a macro holds the session to the end (`calc-skin-host/src/macros.rs:185`,
  `dna-calc-worker/src/workbook.rs:554-578`), so page input queues behind it. VBA `DoEvents`
  behaviour in CalcVBA is [open].
- **Out-of-process COM.** Works only if the runtime exists without a page (4.7, 4.9 step 4).
  `Application.Visible = True` from a client that started DNA Calc hidden must create the UI and
  attach a skin to the running runtime. `UserControl` and the lock-count lifetime follow from the
  runtime, not from the page.
- **Add-in surrogate.** ADDIN_SURROGATE section 2 moves the whole DNA Calc session, `calc-host`, VBA,
  the COM STA and the add-ins into the surrogate; the controller keeps the window, the page and the
  durable copy. In this layering the cut is the skin wire: the runtime (with windows and selection)
  and every face except the page live in the surrogate. The window model is therefore not in the
  controller, and the controller's durable record (section 7 there) records authored commits, not
  view changes. Dialog requests from running code cross with a `parent` id (section 5 there), which
  is the dialog channel the change feed needs anyway.
- **Guarded and Unguarded.** Policy is application state in the runtime (CODE_EXECUTION_POLICY 4.2),
  one decision point for every face. View and application commands carry no capability reach,
  except `Application.Run` and anything that opens files (descriptor `reach`).
- **Wasm.** The runtime, sessions, object model and skin host run in the Web Worker; the page holds
  UI-only state. What crosses the worker boundary is the skin wire: commands with client sequence
  numbers, frames, tiles and dialog requests. No view state is kept only in the page, so a reload
  restores the window as the worker has it. The legacy wire's save-time `SaveWindow` goes away.
- **Several workbooks and windows.** The runtime lists workbooks and windows; `Workbooks.Open` from
  a macro creates a window like any other (visible unless the macro hides it); the UI shows a list of
  windows. `CalculationDomain` becomes the runtime's calculation scheduler over its workbooks rather
  than a second registry (dc-9cbv9). Which workbook's calculation settings apply when several are
  open is [open].
- **Event re-entrancy.** Unchanged in mechanism (nested commands with parent records, the session
  lent to the handler). Moving selection into a view command makes a handler's `Select` inside
  `SelectionChange` the same nested command as a handler's write inside `Change`. Excel's behaviour
  for a handler that selects inside SelectionChange (recursion depth) is [open].
- **ScreenUpdating batching.** One flag in the runtime; frames withheld for every skin connection
  while it is off and a macro runs; status and dialog events still pass. CUBE functions read the
  same flag (`cube.rs`). Restoring it at the end of a run is [open].
- **Undo across UI and macro edits.** One history per workbook today; Excel's undo list scope is
  [open]. Macro runs grouped on every route (today only the new skin route groups them,
  `with_macro_history`), automation writes from COM clients recorded with their origin; whether they
  empty or join the list follows Excel once measured [open]. `Application.Undo` and `OnUndo` read and
  write the same history.
- **A running macro and user input (Interactive).** `Interactive = False` and a running macro both
  block page input at the runtime's admission, not in the page; the page shows the state from the
  change feed.
- **Formula Explorer (skin 0).** Level 0 stays outside this stack: no `calc-host`, no runtime, no
  windows (dependency ceiling, `tools/xtask/architecture.json`). Its `ValuesOnly` application answers
  `ActiveSheet` and `Selection` from its own scratch view (dc-0f1k.12). Inside DNA Calc the Explorer
  tool works on a `Trial` snapshot taken from the active window (`TrialFor`, SKIN_ARCHITECTURE 4.6).
- **Persistence.** On save, each window's records are written to `workbookView` and its sheets'
  `sheetView`s, whatever route saves (`Workbook.Save` from COM writes the same views as the page).
  Today the saved views depend on the route: the legacy page supplies `SaveWindow`
  (`server.rs:4215-4258`), other routes save the file's views plus `sheet_view_overrides`
  (`save.rs:253-310`). SKIN_ARCHITECTURE decision 14 (scroll only in local storage) conflicts with
  `Window.ScrollRow` and with what Excel saves (`topLeftCell`) [ECMA]; see G9.

---

## 7. Gaps and open questions

### 7.1 Gaps in the code

- **G1. The desktop's new page has no object model.** `open_skin_primary` makes a session with no
  `WorkbookAutomation`, observer or macro policy (`app.rs:327-356`). Fix: construction of 4.9.
- **G2. Two `WorkbookAutomation` instances per workbook** with separate application state (2.3).
- **G3. No window entity.** One implied window per workbook; no `NewWindow`; window state in the
  object-model instance. Open: window × sheet records in the session or in the runtime (5.3).
- **G4. Application state is per workbook or per object-model instance:** `EnableEvents`,
  `ScreenUpdating`, `StatusBar`, `DisplayAlerts`, `CutCopyMode`, `Calculation`.
- **G5. Selection is not complete:** no object selection in the session, no sheet groups, no
  multi-area user view for evaluation, merge expansion only on the legacy route.
- **G6. View writes bypass the command route** (3.3): no receipts, no log, no consistent change
  notification (`ScrollRow` and three display flags do not bump the view revision).
- **G7. The UI owns the session** (4.8): page reload replaces the workbook; COM waits for a page;
  `Workbooks.Open` from a macro makes an invisible workbook.
- **G8. No dialog channel** from running code to the page and back (MsgBox, InputBox, file pickers,
  `xlcAlert`); headless answers only.
- **G9. Scroll position has three unconnected copies** (DOM, `sheet_view_overrides`, `SaveWindow`);
  `Application.Goto` ignores `Scroll`.
- **G10. `StatusBar`, `DisplayAlerts`, `Interactive`, `Ready` reach no UI**, and `DisplayAlerts` is
  not reset after a run as documented.
- **G11. Undo grouping of macro runs differs by route** (skin route groups, legacy and COM do not).
- **G12. Clipboard mark has three copies** (object model, skin connection, legacy worker).
- **G13. `calc-host-vba` depends on `calc-skin`** for `ViewRequest`; presentation requests belong in
  the change feed's neutral types.

### 7.2 Open questions (Excel behaviour to record before freezing)

1. Is the undo list per application or per workbook, and does an automation write empty it, join
   it, or neither? Does `Workbook.Close` drop the workbook's entries?
2. Are view changes (zoom, scroll, freeze panes, selection) ever undoable?
3. Is `ScreenUpdating` restored to True when a macro ends (in-process and cross-process)?
4. Are COM calls rejected while a cell is in edit mode, and with which HRESULT?
5. With several workbooks open, which workbook's calculation settings does the application take, and
   when is the mode written back into each file?
6. `Range.Select` and `Range.Activate` on a cell inside a merged area: is the selection expanded?
7. Does `Worksheet_SelectionChange` fire when a sheet switch also changes the selection (DNA Calc
   raises only Deactivate/Activate, `session.rs:2745-2752`)?
8. A handler that selects inside `SelectionChange`: is the nested event raised, and how deep?
9. `Application.Goto` with `Scroll:=True` and `Window.ScrollRow` puts: what `VisibleRange` and
   `topLeftCell` result, in a hidden window?
10. `Workbooks.Open` from a macro in a hidden Excel: is the new window visible (`Window.Visible`)?

### 7.3 Open design questions

1. One `WorkbookAutomation` per runtime, or one per workbook with application state hoisted?
   (Recommendation: one per runtime; per-workbook objects resolved through the runtime.)
2. Window × sheet records in `HostSession` or in `HostRuntime` (5.3)?
3. Should agents and the hosting API get a window? (Recommendation: commands that need a selection
   name a window; agents and embedders may act windowless, as COM clients do with explicit ranges.)
4. How does the companion pane relate to windows? (Recommendation: same window, as
   SKIN_ARCHITECTURE 6.4 already says it shares the one selection; `New window` is a second window.)
5. Do multiple page connections (two browser tabs on `dnacalc serve`) share a window or get one each?
6. Should scroll position be saved to the file as Excel does (revisits skin decision 14)?
7. Does the dialog channel suspend the running command (needs a resumable VBA run) or pump nested
   requests on the owner thread (the surrogate's constrained pump)?

### 7.4 Consequences for the hosting milestones

| Milestone | What stands | What needs revisiting |
|---|---|---|
| **M1** (dc-nm4hb, closed) | `HostRuntime` for workbooks; `SessionCommand` and `execute`; `calc-session-types`; `calc-host` without `calc-skin`; public stepping and seed; the leak fix for explicit runtimes | The acceptance "UI-free core" should read "no UI, view state included". Remaining M1 work gains: window records and `ViewCommand` (G3, G6), application state into the runtime (G4), one object-model instance (G2), `Select` off `SkinIntent`. dc-jq042 waits for those; dc-9cbv9 takes the ownership rule of 5.6; dc-87f1t unchanged. |
| **M2** (`calc-hosting`, `HostConfig`) | `HostConfig` as environment; Guarded by default | `HostConfig` includes `Application.Visible` and the initial windows; the runtime is the thing `calc-hosting` wraps, not a session. The acceptance run should also show `ActiveCell`/`Selection` in a headless run, as recorded for hidden Excel. |
| **M3** (bulk buffers, internal drivers) | unchanged | Drivers move onto the runtime-first construction (4.9), which removes the hand wiring of 4.8 item 5. |
| **M4** (C ABI, COM handoff) | unchanged | The handed-out `Application` is the runtime's one object model; `dnacalc_acquire_application` needs no page. |
| **M5** (Python, .NET, Touchstone) | unchanged | none |
| **M6** (desktop and worker convergence) | goal stands | It is the inversion of 4.8: the desktop and the worker build the runtime first and attach the skin face; the legacy `Server` stops owning the session. Out-of-process COM without a page (API_FACES 3.3) and the surrogate's cut (ADDIN_SURROGATE section 2) depend on it, so it moves earlier than M6, or M6 splits into "construction" (early) and "legacy page retirement" (with the skin M3 switch). |

The skin plan (SKIN_ARCHITECTURE section 16) needs the same correction: `calc-skin-host` connects
to a runtime window instead of owning a session, and its M3 switch commit deletes the legacy
`Server`'s session ownership along with the legacy page.

---

## 8. Review checklist

For the independent review (a different model, given the code and this document's questions, not
its conclusions):

1. Is any view member of Excel's object model missing from 1.1-1.2, or scoped wrongly?
2. Does section 2 miss a copy of shared state, or a route that changes it?
3. Is the command-effect order of 3.2 what the code does?
4. Does the target construction (4.9) work for every executable in section 4, including the
   surrogate and `-Embedding`?
5. Is the line between UI-only and shared state (1.5, 5.3) drawn where Excel's interfaces put it?
6. Do the M1-M6 consequences follow, and is anything that landed made wrong by this document?
