# Review: dc-rfrsj construction inversion after the 2026-12-02 landings

Lane wf3, read-only. Code read in `C:\Work\DnaCalc\DnaCalc-w2` at `f39404a4f` (= `origin/master`; reviewed files unchanged since `18cf616bc`). Beads read with `br show` in DnaCalc-win. Nothing was built or run: every claim below is from source, and "would fail / would pass" statements are reasoning, not test results. Paths are relative to the repo root.

## 1. Verdict per acceptance condition (HOST_LAYERS 8.2, `docs/architecture/HOST_LAYERS.md:1133-1144`)

| # | Condition | Verdict | Evidence |
|---|---|---|---|
| 1a | one selection for page, COM client, VBA macro (desktop, new page) | **not met** | The new page's session is opened by `open_skin_primary` and wrapped in `WireSession::new` (`apps/dna-calc-desktop/src/app.rs:327-355`), which makes a private runtime (`crates/calc-skin-host/src/lib.rs:469-471`). COM is bound to the legacy `Server` (`app.rs:1039`, `automation.rs:13-16,197`). Two sessions, so no shared selection. |
| 1b | macro `StatusBar` is what COM reads and the page shows | **not met** on the desktop; **partly** in the library | COM and VBA scopes both join the thread default runtime (`automation.rs:197`; `crates/calc-host-vba/src/lib.rs:587`), so they share `AppState.status_bar`. The page subscribes to its private runtime's feed (`lib.rs:495`), which that value never reaches. Feed and `Event::StatusBar` work when driven on one runtime (`lib.rs:170-173,1374-1377`). |
| 1c | macro `Range.Copy` is the page's marked copy and COM's `CutCopyMode` | **not met** | `follow_runtime` handles only `StatusBar` and `Selection`; `RuntimeEvent::CopyMark` is dropped (`lib.rs:166-187`). A macro copy is not pasteable by a page (`runtime/feed.rs:154-160`). COM `CutCopyMode` does read the one clipboard (`automation/application.rs:786-794`). |
| 2 | `-Embedding` with no page; no WebView until `Visible = True` | **not met** | Shell shown and WebView created unconditionally (`app.rs:967-979`); `--hidden` discarded (`app.rs:1154`); `LocalAutomation::publish` only inside the page's `hello` (`app.rs:439-447`). dc-fxdaz is open. Library part met: `Workbooks`/`Windows` answer with no workbook (`crates/calc-host/tests/runtime.rs:790`). |
| 3 | headless `ActiveCell`/`Selection` as hidden Excel, incl. `$B$2:$C$3` through a VBA function | **partly** | Multi-cell case passes through a VBA function on two backends (`crates/calc-host-vba/tests/opened_projects.rs:3405-3429`). It sets the selection with `session.dispatch(SkinIntent::Select)` (`:3422`), not through the runtime or a stored `<sheetView>`. With no selection made, the user view is A1 of the loaded active sheet with empty areas (`crates/calc-host/src/recalc.rs:452-465`); the file's stored selection is not read. No hosting-API run exists (`crates/calc-hosting` is absent). |
| 4 | desktop page reload keeps workbook, selection and scroll | **not met** | Legacy `hello` builds a new `Server` (`app.rs:425-435`); skin handshake opens a new session (`app.rs:398-405`). The settled scroll report is stored (`lib.rs:1418-1431`) but no query or event sends it back to a page (no reader of `top_left` in `calc-skin-host` except `lib.rs:1220`). dc-chag4, dc-0xtsp open; dc-e3kz8 in progress. |
| 5 | every existing test and corpus counts unchanged | **not verified** | Close notes report `cargo xtask check` green (dc-h23a0: 2366/0, dc-jvf75: 2368/0). No close note of today reports a corpus-count run; I ran nothing. |

Scope items of 8.2 beyond the five conditions: call stack replacing the frame thread-locals: **not met** (`EVENT_SESSION` at `crates/calc-host/src/automation.rs:158,585-600`; dc-87f1t in progress, blocked on a CalcVBA callback context). One `ExcelObjectModel` per runtime: **partly** (shared `BookState`, leases, `CallerContext`; still one `WorkbookAutomation` with its own handler table per scope, `automation.rs:246-265`). Skin host over the runtime: **partly** (holds the runtime's handle, `lib.rs:93-99`, but still dispatches on the session, finding 4).

## 2. Findings, ranked by risk

**F1. No production path puts a page and an object model on the same runtime. (high; owned by no bead)**
`WorkbookAutomation::with_runtime` and `with_caller` have no caller outside `crates/calc-host/tests/runtime.rs`. Every production object model joins the thread default runtime: VBA projects (`calc-host-vba/src/lib.rs:587`), desktop COM (`apps/dna-calc-desktop/src/automation.rs:197`). Every production page host makes its own: `SkinHost::with_host_profile` (`lib.rs:469`), legacy `Server::new` (`apps/dna-calc-worker/src/server.rs:483`), `serve` (`apps/dnacalc/src/serve.rs:402`), the preview worker (`apps/dna-calc-preview-worker/src/lib.rs:20`). Consequences:
- A macro run from a page publishes `StatusBar`, `CopyMark` and `Selection` on the default runtime's feed; the page listens on another. The page still sees the macro's selection only through the old session compare (`lib.rs:184-186`), with cause `Open` instead of `Macro`.
- A page Copy marks the page's runtime (`lib.rs:1259-1265`); a macro's `CutCopyMode` reads the default runtime. Two clipboards again (G12), across runtimes instead of across structs.
- Only `dna-calc-desktop --engine` is consistent (`engine.rs:408-409` subscribes to the default runtime).

**F2. Three identity spaces for one workbook; the "window table owns it" claim holds only after an object model touches the session. (high)**
`adopt_session` takes a caller-chosen key: `1` (`lib.rs:470`, preview `lib.rs:28`), `0` then a counter (`server.rs:484,2195-2199`), `next_book` (`serve.rs:459`). The object model's workbook id comes from `join_scope`/`next_identity` (`automation/books.rs:273-283,312-317`) and keys `WindowTable` and `BookState`. Nothing ties the two. The session's selection and view cells become the table's only inside `WorkbookAutomation::context_changed` (`automation.rs:726-727`); a session adopted by a page host keeps private cells (`session.rs:961-969`, `state.rs:1405-1413`). So `runtime.window_selection(book, 1)` (`books.rs:260-266`) answers an empty default for every `serve` and preview workbook, and the tests that pass align the ids by hand (`tests/runtime.rs:284-285,940-941`).

**F3. `serve` tabs are isolated by decision (dc-ry6sx) but their macros share application state. (medium-high; plausible, not run)**
All tabs' VBA scopes join the owner thread's default runtime, and `context_changed` hands each session that runtime's `EnableEvents`, `ScreenUpdating` and `DefaultFilePath` cells (`automation.rs:707-711`). A macro in one tab that leaves `EnableEvents` or `ScreenUpdating` False changes the other tab; `next_frame` then withholds that tab's frames (`lib.rs:1307`). Before dc-tz46c these were per session. Follows from F1.

**F4. Old paths mirrored, not deleted.**
- Skin host keeps its own `selection` copy and `object_selection` and reconciles by comparing with the session at four sites (`lib.rs:106-108,184,613,1052,1282`). HOST_LAYERS 5.3 moves object selection to the window record.
- Two ScreenUpdating withholding mechanisms: the feed's (`runtime/feed.rs:130-138`) and the skin host's own (`lib.rs:1307`). `RestoreMacroCheckpoint` sets the cell directly (`session.rs:2696`), so no `ScreenUpdating(true)` event is published.
- View writes from a page bypass `execute_view`: gridlines, formulas, outline symbols, view mode, zoom, freeze, undo/redo all go to `session_mut()` (`lib.rs:1175-1201,1236,1275`). Only select and scroll are runtime commands (`lib.rs:737-746,1425-1431`).
- `BookState.active` and `BookView` are a refreshed cache of session state (`automation.rs:198-208,279-283,737-752`). dc-w9w0r moved `Snapshot` into the runtime; its own note says "same staleness as before". Two owners of the active cell: the selection cell and `book.active` (read at `automation/window.rs:365`).
- `ViewCommand` is keyed by workbook, not window (`runtime/exec.rs:40-52`); zoom and scroll through it always hit window 1, while `Window.Zoom` on window 2 writes the table directly (`window.rs:377-383,457`). `Window.Selection`/`ActiveCell` of any window answer window 1's (`window.rs:265-273`). Owned by dc-29zzx (P3).
- Legacy `Server.runtime` is a private runtime nothing else reads (`server.rs:95,483-484,688`): dc-d7od5 is met in letter only. `next_clip`/`clipboard_session` remain (`server.rs:119,509`).
- Freeze is still an undoable model edit (`exec.rs:143-156`), G3 unchanged; `sheet_view_overrides` still lives on `HostState` as a handle (`state.rs:223`).

**F5. Borrow and re-entrancy hazards.**
- `execute_view` holds `RefMut<HostSession>` across `dispatch_from`, which raises SelectionChange into VBA (`exec.rs:169-174`). This contradicts 5.8 ("events raised after the session returns, no borrow held"). A handler that calls `execute_view` on the same workbook gets `busy`; object-model calls survive only through `EVENT_SESSION`.
- The skin host holds its `State` `RefMut` across that same call (`lib.rs:799-805` into `:737`), and `State::session()`/`session_mut()` use panicking `borrow()` (`lib.rs:130-136`; also `attach` `:486`, `advance` `:573`). Harmless while page and object model never share a session; once F1 is fixed, a page packet arriving in a nested pump (MsgBox, outgoing COM call) panics instead of returning `busy`.
- `adopt_session`, `session_of`, `release_session` use panicking borrows of `domain` (`exec.rs:71,76,86`) while `calculation_domain()` hands out a public `RefMut` (`books.rs:251-253`). A `Workbooks.Open` from code running under that guard would panic. No production caller holds it today.
- Feed queues are unbounded: a subscriber that stops draining, or `ScreenUpdating` left False, grows them without limit (`feed.rs:122-138,162-166`).
- `attach_book` and `serve`'s release drop the session but not window or book records (`books.rs:203-205`; `serve.rs:452-455`); only `unregister` calls `windows.forget` (`books.rs:881-883`).

**F6. Tests that do not prove what their bead claims.**
- dc-s684m (closed; acceptance "macro StatusBar set seen on the page feed") and dc-5namd slice 1 ("COM-side Range.Select shows up"): both tests call `runtime.execute_app/execute_view(Actor::Macro, ..)` directly (`crates/calc-skin-host/tests/workbook.rs:4367-4369,4404`). No macro or COM scope is involved, so they pass despite F1.
- dc-e3kz8 `a_settled_scroll_report_is_kept_by_the_runtime` asserts the session's value (`workbook.rs:4446`); no window-table read. It would pass with the table deleted.
- dc-gfac4's close note cites `macro_and_runtime_select` for `window_selection == session selection`; that assertion is in a different test (`tests/runtime.rs:297`), which aligns ids by hand (F2).
- dc-o8nc0 `macro_and_runtime_select...` uses the default `Actor::Face` scope and a `Hosting` runtime select (`runtime.rs:937,960`); no VBA macro, no page. The page half is a separate skin-host test on a private runtime.
- dc-rnn68 test simulates macro end with `execute_app(Actor::Hosting, SetScreenUpdating(true))` (`runtime.rs:742`); the real path (`session.rs:2696`) publishes nothing.
- dc-h23a0 `zoom_and_scroll_are_per_window` reads and writes through the same object-model path (`runtime.rs:524-532`); it does not cover `ViewCommand`, save, or a page.
- dc-6n34w and dc-d7od5 tests assert only pointer equality of the adopted session (`preview-worker/src/lib.rs:41-48`; `server.rs:6993-7002`).
- dc-hsr68 closed without "one handler table / one Application identity"; the remainder list in its close note omits it.

## 3. Next steps

1. **Make the runtime an argument everywhere (fixes F1, F3).** `calc-host-vba` `prepare*` and the desktop `bind_automation` take `&Rc<HostRuntime>` and use `with_caller`; delete `WorkbookAutomation::new`'s default-runtime join from production paths. Acceptance: a skin-host test that loads a real VBA project into an attached workbook, runs a macro that sets `StatusBar`, selects and copies, and sees all three on the page connection with cause `Macro`.
2. **One workbook id, issued by the runtime (fixes F2).** `adopt_session` returns the id (no caller-chosen key), binds the window-1 selection and view cells at adoption, and `join_scope` resolves to the same id. Then delete the hand alignment in the tests.
3. **Desktop inversion (dc-jfr2f, dc-fxdaz, dc-chag4), Windows lane.** One runtime in `app::run` before `Shell`/`WebView`; both page kinds attach to its workbook; `LocalAutomation` published before any page; `hello` re-attaches instead of `Server::new`. This is what conditions 1, 2 and 4 wait on.
4. **Finish the skin host as a face (F4, F5).** Handle `CopyMark` in `follow_runtime`; route view toggles, zoom and freeze through `execute_view`; drop `lib.rs:1307` in favour of the feed; replace `borrow()` with `try_borrow` returning a typed refusal; release the `State` borrow before calling the runtime.
5. **Events after the borrow (5.8).** `execute_view` collects the events due and raises them after dropping the `RefMut`; this is the piece of dc-87f1t that does not need the CalcVBA change.
6. **Reopen or re-scope** dc-s684m, dc-d7od5 and dc-e3kz8's test against F6, and run the corpus counts once on a Linux lane for condition 5.
