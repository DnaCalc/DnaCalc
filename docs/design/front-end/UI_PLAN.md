# DNA Calc UI plan

[Skin architecture](SKIN_ARCHITECTURE.md) §20 describes the page in use.
[Host layers](../../architecture/HOST_LAYERS.md) §§5 and 8.2 describe ownership of the
workbook, window and commands. This plan sets the next work under **dc-1vsn6**.
The baseline is master at `255ed5f33`, including the four U1 changes. The exits below
are work to demonstrate. Source inspection alone establishes none of them.

## The views we support

**Classic is Excel for Windows, exactly**, on every platform. Compare a clean Classic with
the same Windows Excel build, scale, locale, window size and workbook. Compare File, tabs,
groups, controls, Alt paths, Quick Access Toolbar (QAT), Name Box, formula bar, grid, sheet
tabs, status bar, menus and dialogs, including keyboard and mouse behaviour. Show a missing
Excel control disabled with a reason and owner. Count it as a gap. A working layout with gaps
still falls short of compatibility. The engine implements Excel only. All presentations
share its cells, names, graph and history.

The default title-bar menu has this order, followed by installed Custom views.
`apps/dna-calc-preview/src/bin/dna-calc-preview-web.rs` is the composition root.

| Entry | Identity and job |
|---|---|
| Classic | `classic` opens the workbook on the worksheet or chart sheet. |
| Inspector | `inspector` follows selection through dependencies, trace, errors and inventory. |
| Notebook | `notebook` presents a chain of cells and prose with Jupyter keys. |
| Model map | `map` shows structure, values and wires. |
| App | `app` runs the workbook's published page. |
| Forms maker | `forms` authors that page in the same renderer. Both are installed by `dna-view-app`. |
| Formula Explorer | `explorer.dock` opens a tool over the current selection. `install_docked` registers `ToolSpec`, so opening it keeps the stage. Standalone `skin-0` stays level 0. |

**Custom** is a separate kind parallel to Classic. One compiled implementation mounts any
number of named `dna.view/1` documents from people or agents. It can be just a bound page,
or a grid with entirely different controls. Its title always identifies it as Custom.
Retro is the default starter. Excel Ribbon starts with a fully editable copy of the public
ribbon definition. Blank starts empty. **Agentic** (dc-uzzx8, [design](AGENTIC_VIEW.md))
starts with the grid, a chat, a microphone and live suggestions, and few other controls. Every change
is a proposal with a preview and explicit acceptance, and lands as one history step. No agent is
connected yet.

Only Excel's own customization changes Classic's contents. A skin can change its look.
The switcher belongs to DNA Calc, outside the Excel surface. Put DNA-only tools there,
in search and in docks. A permanent DNA tab would change Excel's default tab set. Offer
that group as a Custom composition. Trust cards, permission prompts and the way out of a
preview stay under shell control. Every view respects authored cell formatting, access
checks and value provenance. No skin can make a cached, stale or refused value look calculated.
Classic keeps its status strip, semantic colours, focus and line conventions. These are
defaults that Custom can rearrange while retaining visible errors, focus and provenance.

## What changed since the owner's walkthrough

The browser observations at `2cf561047` are regression cases. The misaligned editor, dropped
keys, missing composed text, wheel stopping at row 36, resize grips, missing + and status
figures now have code and smoke cases in U1. They still need the run below. The Deck mixes
shell buttons with Classic's 15 `DeckButton` entries. Browser Open is a file input and the
recovery offer spans views. Key-tip paths do not measure button coverage. The App empty
state is legitimate for a new book. The map has a drill-down. Notebook misses lone formulas.

`b05cca0d7` removed the old page. `05a46ecdb`, `56b41f0ae` and `ccd9d9af4` moved the
desktop and serve and removed the old worker, model and protocol. Build on today's page,
`dna-calc-preview-worker`, `WireSession` and `Connection`. WebView2, the browser and
`dnacalc serve` display that page. The fourth contract carrier is in-process.
The host sends data. Rust page components in shell, kit, grid and views draw it.
Native pickers and isolated add-in content remain capabilities behind that boundary.

## Order and evidence

1. **U0 runs first.** Negotiate the contract, extend its facts and commands, then expose the
   blocks. Build the document plumbing before the starters. Prove both interoperability
   and that a stranger can compose a view. U1 needs verification only, independent of this work.
2. **U2** completes the Windows ribbon and customization on the shared profile started in U0.
   **U3** draws U0's surfaces. Prompt work can start when that contract is ready. Add-in
   insertion needs the ribbon table. **U4** can proceed alongside U2 and U3 on the public
   blocks and switching rules. The migration checks at the end follow their named work.
3. Read each numbered section in order. The listed dependencies take precedence over section order.
   `dna-kit/session.rs` means `apps/dna-kit/src/session.rs` and `calc-skin/workbook.rs`
   means `crates/calc-skin/src/workbook.rs`. New names are proposed additions.

For page exits extend `apps/dna-calc-preview/tests/smoke/cases.rs` and the actions in
`tools/xtask-harness/src/app.rs`. Exercise controls and read `data-command`, `data-dnacalc`
and `__dnaProbe()` through the installed WebView2 app, browser worker and served page.
Reuse `apps/dna-shell/tests/session.rs` and `dialogs.rs` for packet-level behaviour.
Record carrier, build, fixture, expected and observed behaviour, including refusals.
A capability refusal satisfies a negative case only. Run positive native cases on Windows.
Use the public Excel UI, documented object model, published formats and our own captures.

## Decisions on the review's questions (2026-12-21)

- **Clean Classic comparison:** the Excel for Windows build on the owner's PC, en-US, 100% scale, at 1920×1080 and 1366×768. Record the build with each comparison. **Retro** follows Excel 2003, the last menu-and-toolbar release, for menu order and mnemonics.
- **A personal change to an unlocked installation:** kept until the deployment's revision changes. Then the person chooses again, as the plan says.
- **The Excel Ribbon starter:** a checkbox "Include my Excel customizations", off by default. The copy never carries live add-in callbacks.
- **OK in Customize Ribbon and Customize QAT:** saves DNA Calc's own settings only. Writing Excel's `Excel.officeUI` is a separate, explicit "Export to Excel" action, because DNA Calc does not change another product's settings unasked.
- **Order inside U0:** the Custom mount (U0.20) needs only the blocks it mounts (U0.15a–e) and `dna.view/1` (U0.19). It does not wait for Classic's own recomposition (U0.16), which runs alongside and gates only the boundary check (U0.29) and the proof (U0.30). The view document does not wait for the Excel ribbon renderer (U0.18); only the Excel Ribbon starter (U0.27) does. So the plumbing and Retro arrive before Classic is rebuilt on the blocks.

## U0 · Stabilize calc-skin and open the blocks

### U0.01 Negotiate the contract and publish its reference

**dc-gu3wk**

`calc-skin/wire.rs` already checks `Envelope { schema, request, message }` against
`SCHEMA_VERSION = 1` before decoding the body. `hello:skin-v1` in
`calc-skin-host/wire_session.rs` selects a native transport. The worker calls
`Connection::handle` directly. Neither mechanism negotiates features.

Keep the marker and framing check. Add `WorkbookRequest::Hello { major, minor, features }`
and `WorkbookReply::Welcome { major, minor, features, capabilities, incarnation, window }`
before Open or watches. Start at 1.0. Use the lesser minor and intersection of feature
strings. Extend `Capabilities { read_only, supported, platform_reserved_chords }` and
refresh from `WorkbookSummary`. Origin and `WritePolicy` come from `connect`. Gate new
variants on negotiation, default added optional fields and keep older meanings. Use a new
major for incompatible semantics. Reject a different major before edits. Distinguish a
framing `SchemaMismatch` and offer reload on legacy or missing Hello. Roll out host first.

Implement once in `calc-skin-host/lib.rs` and `dna-skin-runtime/client.rs`. Queue initial
requests until Welcome, clear pending IDs on reconnect and resubscribe after attaching.
Extend `tools/xtask-harness` to publish rustdoc plus a generated index of requests, replies,
events, queries, refusals, required features and versioned examples from the definitions.

**Exit.** Current and older minors interoperate on shared features. Unknown optional fields
decode, unnegotiated variants never go out, and mismatched framing, major or missing Hello
give distinct errors with zero writes. A variant missing from the index fails the reference check.

### U0.02 Give host surfaces a typed round trip

**dc-yxxe8** · Needs U0.01

`calc-skin/macros.rs` already has `ViewRequest` and `workbook.rs` has `Event::MacroView`,
`TryOn`, `StatusBar` and `CopyMark`. A posted event cannot answer a suspended call.
Extend those modules and `wire.rs` with these portable types.

| Payload | Data and reply |
|---|---|
| `SurfaceRequest` | `{ id, parent?, incarnation, window, workbook, owner, revision, modal, body }`. Host assigns IDs and binds the answering connection and call frame. |
| `Prompt` | `MsgBox { title, text, buttons, icon, default_button, help }` returns a button code. `InputBox { title, prompt, default, position, help }` and `ApplicationInput { …, type_mask }` return text, number, Boolean, error, array or range `SourceRef`. Preserve cancel separately from empty text. |
| `FilePrompt`, `Alert` | Open/save kind, filters, index, suggested name, multi-select, title. Reply with granted file handles and display names or cancel. Alert carries choices, default and reason. The host resolves local paths. |
| `Form` | Instance, form ID, caption, bounds, modality, ordered control IDs, kind, props, values, tab order and focus. Show, patch, hide and close. Events carry control, event, value and sequence. |
| `Contribution` | Provider, generation, placement (ribbon, QAT, File, context or CommandBars), ordered control tree, properties and opaque action tokens. Replace, invalidate or remove. Invoke with click, toggle, selection or text. |
| `Pane` | Instance, provider, title, side, size, content handle, visibility and focus. Reply with opened, resized, hidden, closed or refusal. No script, raw HTML, native pointer or arbitrary URL. |
| `Service` | Print, preview or measure text with a stamped job and bounded inputs. Return disposition or dimensions. Debug availability and stopped state are published facts. |

Use `Message::Surface` for urgent requests, updates and cancellation, `WorkbookRequest::AnswerSurface`
and `SurfaceInput` for replies and live events, `Accepted` or typed `Failure` for acknowledgement.
Echo the surface ID, incarnation and revision independently of `Envelope.request`. Keep the
original command outstanding until completion. Persistent items reconcile by provider and
generation on attach. Never replay a modal reply. Retain `Event::StatusBar` for one-way text.

In `calc-skin-host/{lib,wire_session}.rs` queue by owning connection, release borrows, drain
on idle and after requests. Extend `Client::deliver`, `Changes` and `dna-kit/session.rs`
with a surface inbox independent of the edit barrier. During `ScreenUpdating=False` hold
painting frames but let prompts, status, cancellation and replies pass. Only the top modal,
its children and its answer are admitted. Reject stale, duplicate, wrong-type or foreign
answers. Close, disconnect, workbook replacement or provider unload cancels pending calls
once, revokes handles and restores focus. Unavailable capabilities return `NotAvailableHere`.
U3 supplies presenters and macro suspension.

**Exit.** Send each family over real packet paths, including nested prompts and modeless
updates. Wrong-window replies and second answers never resume work. Closing during a wait
unblocks the caller once, even with screen updates disabled.

### U0.03 Deliver application status and marked copy to the page

**dc-20efh** · Needs U0.01

`calc-host/runtime/feed.rs` and `calc-skin-host/lib.rs` already publish status and copy.
`dna-skin-runtime/client.rs` extracts Try-On and macro view requests but drops these readouts.
Carry `text: Option<String>` and `mark: Option<CopyMarkArea>` into `Changes` and
`dna-kit/session.rs` signals. Seed on attach, reset on replacement and distinguish clear
from no update. Draw text in `dna-shell/workbook/status_bar.rs` alongside U1's mode and
figures and the copy outline in `dna-grid/lib.rs`. Keep both usable from public blocks.

**Exit.** A macro sets and clears status while idle and with screen updating off. Text
arrives promptly and clears back to Ready. Range.Copy and clear update the outline after
painting resumes. Page, macro and COM agree, including after reconnect.

### U0.04 Finish the shared window and application route

**dc-rfrsj** · Needs U0.03, dc-chag4, dc-fxdaz, dc-gigu3, dc-jfr2f

`HostRuntime::adopt`, `execute_view`, `execute_app`, the call stack and `SkinHost::attach`
exist. The preview worker builds a runtime. Desktop `app.rs::open_skin_primary` joins the
thread runtime after a provisional COM book. `dnacalc/serve.rs::open_skin` opens a book
per channel. Do not infer shared identity or reload survival from those constructors.

Finish HOST_LAYERS §8.2 in `calc-host/runtime/{exec,feed}.rs`, `calc-skin-host/lib.rs`,
desktop `app/classic_com.rs`, `carrier.rs` and worker/serve roots. Reuse dc-jfr2f,
dc-fxdaz, dc-chag4 and dc-gigu3. Bind each face to the runtime-issued workbook and
window. Reattach by a scoped reconnect handle on desktop and serve, with fresh connections
for independent books. Browser reload ends its dedicated worker and follows
`recovery_store.rs`. A view switch never opens a book.

**Exit.** Show selection and active cell in all directions between page, VBA and COM, one
status and marked copy, no duplicate events. Prove headless `$B$2:$C$3`, `-Embedding`
Add/write/calculate/read before Visible with no WebView, and desktop reload preserving book,
selection and scroll. Verify serve reconnect and browser journal separately. Record §8.2
regression and unchanged corpus evidence before closure.

### U0.05 Retire SkinIntent without changing ingress or replay

**dc-jq042** · Needs U0.04

The old hold dc-k4jeh is closed. `calc-host/session.rs` still stores `SkinIntent` in the log.
`dispatch` uses UI ingress and `execute(SessionCommand)` uses automation ingress. Replacing
the former mechanically changes Change versus calculation order. Follow HOST_LAYERS §5.5.
Derive ingress from the actor, translate at `calc-skin-host/{lib,batch}.rs`, use runtime
view/application commands and session edits, and record replayable commands including paste,
interest and selection effects. Move production paths, then fixtures and replay, then delete
the enum and dispatch adapter. Check desktop `engine.rs`, `fetch.rs`, `xlc.rs`, CLI
`cells.rs`, `session.rs`, `serve.rs`, shell tests and tools, including test-only uses.

**Exit.** No `SkinIntent` callers or stored variants remain. Replaying edits, selection,
paste, Undo and Redo gives the same history and published cells. UI and automation
retain their separately recorded P22 event order.

### U0.06 Expose selection state for every command surface

**dc-28yxi** · Needs U0.01

`CommandSpec { id, label, enabled: When }` in `dna-skin-runtime/commands.rs` describes a
predicate. `query::CellFormatFor { areas, active }` already returns `CellFormatFacts.common`
including mixed fields. `Geometry` returns frozen counts, `zoom`, `show_grid_lines` and
`view_mode`. Reuse `Summary`, `History` and the current `Selection`. Add missing edit
permissions and protection to typed queries in `calc-skin/{query,workbook}.rs` and
`calc-skin-host/{query,cell_format}.rs`. Keep command IDs out of host queries.

Add `StateBinding` to the spec and resolve `CommandState { enabled, checked, value, reason,
stamp, selection_seq }` once in `dna-kit/session.rs`. Use `Unsupported`, `Pending`, `Mixed`
or `Known(T)` for applicable fields, distinct from false or blank. Map Bold, Wrap, font name,
size, number format, alignment, Freeze, Gridlines and zoom. Share watches by selection and
sheet, respect budgets, invalidate on focus, mode, permissions and frame changes. Ignore
late or partial answers for another selection. Recheck at dispatch. `Session::run` obtains
`CommandTable::handler` and releases the borrow before invoking it. Preserve deferred entry
and preview ordering through that route.

**Exit.** Select bold, plain and mixed ranges and move before a delayed reply. All consumers
agree on state and availability. A protected edit refuses even from a key or sequence.
Undo updates the readings.

### U0.07 Export the complete command table

**dc-oqro6** · Needs U0.06

`CommandTable` stores specs and handlers in a map. `search` filters unavailable commands
and `Invocation.args` is JSON. Add an ordered iterator and `CommandDescriptor { id, label,
args_schema, defaults, enabled_when, state_binding, idMso[], chords, scope, capability,
unavailable_owner }`. Map built-ins through the shared profile, allow several placements
and no Office ID. Declare no arguments as null. Validate arguments at the same entry used
by keys, controls and sequences. Keep executable handlers and provider tokens private.

Extend `dna-skin-runtime/commands.rs`, `dna-kit/{view,session}.rs` and the preview composition.
Export after actual shell, view, tool and file registrations. Have `tools/xtask-harness/src/app.rs`
collect deterministic data through the page probe for the guide and validator. Publish
live `{ id, state }` separately on demand, scoped to the session. Include disabled commands
and runtime contributions, identifying temporary scope. Never embed workbook values in
the static export.

**Exit.** Every registered ID appears once, including disabled, dock and parameterized
commands. Compare the export to the running table on each page carrier. `grid.bold`
resolves from the first `Bold` mapping, a valid invocation toggles once, bad arguments and duplicate IDs
fail visibly, and removed contributions disappear.

### U0.08 Finish sheet identity, visibility and edit receipts

**dc-qwlhk** · Needs U0.01

U1 already carries `InsertWorksheet { name, sheet }`, `InsertWorksheetBefore/After`,
`RenameSheet`, `MoveSheet { sheet, position }`, `DeleteSheet` and `SetSheetHidden`
in `calc-skin/workbook.rs`. `calc-skin-host/batch.rs` translates these to host edits.
Retain the distinct placement rules and `ModelProperty::Worksheets` preview. Return the
active sheet and resulting selection with the runtime receipt. Never select twice.

`SheetSummary.visible` collapses Hidden and VeryHidden. Extend the summary with a typed
`visibility` from `calc-doc-model/sheet.rs`, keeping the Boolean projection for older
clients. Update `calc-skin-host/query.rs`, `dna-kit/dialogs/sheet_tabs.rs` and
`dna-shell/workbook/sheet_tab_menu.rs`. Only Hidden goes into Unhide. Enforce visibility,
last visible sheet, stale target, protection and confirmation in the host as well.
All authored changes below share the preview, history and save route. Group membership
belongs to the window.

**Exit.** In host and page cases with visible, hidden, very hidden and chart sheets, insert
on either side, rename, reorder, hide, unhide and delete. Check active tab, formula
references, Undo/Redo and reopen. VeryHidden cannot be exposed by a forged Unhide.
A stale or last-visible operation leaves stamp and history untouched.

### U0.09 Copy a sheet within its book

**dc-e0v7r.1** · Needs U0.08

`dna-kit/dialogs/sheet_tabs.rs::move_commit` refuses Create a copy. `calc-host/automation/sheet_copy.rs`
already plans much of Worksheet.Copy, including naming and paste. Extract a shared host
planner below both faces. Add `ModelChange::CopySheet { sheet, before: Option<Sheet> }`
in `calc-skin/workbook.rs` and preview in `calc-skin-host/batch.rs`. Reserve the new ID,
resolve end placement and name collisions, prepare edits and activate in one receipt.
Reuse dc-oxh8w.43 for unsupported sheet content. Never leave a partial clone.

**Exit.** Copy before a tab and at the end through Move or Copy. Check the free `Name (2)`
name, relative formulas, styles, local names and objects after reopen. One Undo removes
the copy. A refused object leaves the book unchanged.

### U0.10 Persist and undo Tab Color

**dc-e0v7r.2** · Needs U0.08

`dna-kit/dialogs/sheet_tabs.rs` names the missing colour action. Import paths in
`calc-doc/xls/features.rs` and `xlsb/sheet.rs` already encounter `tabColor`. Add editable
`tab_color` to the sheet model and `SheetSummary`, with theme plus tint or explicit RGB,
and `None` for No Color. Carry `SetTabColor { sheet, color }` through `calc-skin/workbook.rs`,
`calc-skin-host/batch.rs`, `calc-host/actions.rs`, `calc-doc-model/sheet.rs` and CalcDoc's
worksheet load/save for `sheetPr/tabColor`. Reuse the colour chooser and draw the selected
and inactive tabs in `dna-shell/workbook.rs`.

**Exit.** Choose a theme tint, a standard and a custom colour, then No Color. Verify each
tab appearance, Undo, Redo and Excel reopen, including preserved theme identity.

### U0.11 Protect sheets and workbook structure through the same host checks

**dc-7z17s** · Needs U0.08, U0.02, dc-9b7zd

Reuse `calc-host/{sheet_protection,automation/protection}.rs`, `calc-doc/save/mod.rs` and
dc-9b7zd/dc-ml3k0. Add typed sheet and book protection facts and operations
`Protect { target, allowed, credential_handle }` and `Unprotect` in `calc-skin/workbook.rs`.
Target a sheet or workbook structure. Keep secrets in a short-lived prompt exchange,
out of documents, exports, replay and notices. Share enforcement with VBA. Extend
`calc-skin-host/{query,batch}.rs` and kit Review and tab dialogs. Recheck locks at commit.
Use the recorded Excel undo boundary for protection, including irreversible warnings.

**Exit.** Protect, reopen and unlock using the two dialogs. A locked cell refuses, an
allowed edit succeeds, structure protection blocks copy, reorder and deletion. Cancel and
wrong credentials change nothing. Check history before and after against Windows Excel.

### U0.12 Complete grouping and grouped edits

**dc-3jp4w** · Needs U0.08, dc-xf7g3

`Selection.grouped`, `Session::group_worksheets`, `Connection::select` and
`HostRuntime::select_worksheets` already support groups, Ctrl/Shift tabs and Select All. Existing smoke covers grouped
format, borders, paste and copy. Extend
`dna-shell/workbook.rs`, `dna-kit/dialogs/sheet_tabs.rs` and `calc-skin-host/{lib,batch}.rs`
for explicit Ungroup and remaining active-tab and mixed-permission cases. Resolve eligible grouped
entry and formatting against the window at the expected selection sequence. Preflight all
members, commit once, handle hidden/deleted members and distinguish a qualified single-sheet
range from ActiveCell. Share the runtime behaviour with dc-xf7g3.

**Exit.** Group two visible sheets, enter and format once, observe both, undo once per edit
and ungroup. Selecting alone adds no model history. A stale group or protected member
cannot leave a partial write. Compare SelectedSheets and qualified range writes with VBA.

### U0.13 Move or copy between books

**dc-kmupr** · Needs U0.09, U0.04, dc-fa8cx

The dialog currently lists only this book. Use dc-fa8cx's Excel evidence and the shared
copy planner. Add `TransferTargets` returning allowed workbook IDs, captions, ordered
sheets and revisions. Add `TransferSheets { from, to: Existing | New, sheets, before,
copy, expected_stamps }` to the runtime operation path in `calc-skin/workbook.rs`,
`calc-skin-host/{query,lib}.rs` and `calc-host/runtime/exec.rs`. `dna-kit/dialogs/sheet_tabs.rs`
binds To book and Before sheet by identity. Preflight names, external references,
permissions and both revisions before publishing either side. Use a coordinated receipt
and the measured Excel history boundary. Refuse unsupported transfer loss before editing.

**Exit.** Move and copy to a second open book and a new one. Compare references, names,
active window, undo availability and reopen with Excel. Close the target after preview
and verify that the source and other books are unchanged.

### U0.14 Run one contract suite on four carriers

**dc-8vbu4** · Needs U0.02, U0.03, U0.05, U0.06, U0.10, U0.11, U0.12, U0.13

Extend `tools/xtask-harness/src/app.rs` and the real session fixtures in
`apps/dna-shell/tests/session.rs` and `crates/calc-skin-host/tests/{workbook,macro_feed}.rs`.
Define `Case { fixture, features, steps, expected }` once. Drive the same client and
`Packet { envelope, bytes }` through in-process `Connection`, preview worker `postMessage`,
installed WebView2 `SkinCarrier` and serve WebSocket `WireSession`. Native startup,
transport and observation are the only adapters. Exercise the actual ordered desktop
packet route in `app.rs::post_skin_packets`, including binary data.

Compare correlated replies, stamps, provenance, budget coverage, conflicts, watch removal,
selection echoes, preview/commit/Undo/Redo, tile-before-frame and reset, screen suppression,
sheet edits, command facts and reconnects. Drive each U0.02 family with a host fixture on
the same connection, including cancel, invalid reply and disconnect. Separate protocol
coverage from U3's real-provider cases. Report cases per carrier, failure and reason.
Normalize generated IDs only by consistent mapping.

**Exit.** The same cases pass on all four, including deliberate Hello mismatch, missing
tile and capability refusal. Dropping an answer or reordering a frame fails its case.
A skipped carrier or a mock-only presenter cannot satisfy the exit.

## U0 · Public components and documents

### U0.15 Describe and validate the public blocks

**dc-y5w7h** · Needs U0.07

`dna-kit/lib.rs::Registry` holds views, tools and a formula mount. `PageRenderer` in
`dna-kit/page.rs` matches component strings. `dna-skin-runtime/skin.rs::validate_page`
checks only a subset of required slots. Define portable `BlockSpec { id, version, label,
regions, props_schema, slots, commands, states, capabilities, focus, cardinality, example }`
and `SlotSpec { name, source_kind, direction, required, many }` beside the validator.
Register kit mount functions against these descriptors in `dna-kit/view.rs`. The preview
root installs grid and tool factories. This keeps the kit independent of grid and views.
Validate identifiers, required slots, unknown properties, read/write direction, region,
command arguments, extension requirements and multiplicity before mount.

| Public blocks | Existing source and addition | Exit for the block |
|---|---|---|
| `grid`, `chart-sheet`, `print-preview` | `dna-grid/{lib,printing}.rs`, Classic's `chart_stage`. Expose sheet routing and cancel. | Change from a worksheet to a chart and back in Custom, print a selection, Esc restores grid focus. |
| `name-box`, `formula-bar` | `dna-shell/workbook.rs`, `dna-kit/formula_bar.rs`, `dna-formula-ui/formula_field.rs`. Publish navigation, caret, point and commit. | Go to B2 by name, point in another sheet and cancel without a write. |
| `sheet-tabs`, `status` | `dna-shell/workbook/{sheet_tab_menu,sheet_rename,status_bar}.rs`. Expose add, tab actions and ordered mode, flags, aggregates, view, zoom and application text items. | Add after, rename, undo, select numbers and change zoom from two layouts. |
| `menu-bar`, `toolbar`, `ribbon`, `qat`, `context-menu`, `search` | Kit menu primitives, shell search and tips. Supply ordered nodes and placement. | Invoke Bold by key, menu, search and button, with identical enabled and mixed state. |
| `dialog`, `panel`, `page` | Kit `dialog/{model,frame}.rs`, `DockSpec`, `PanelSpec`, `PageRenderer`. Supply command, panel ID or page reference, side and size. | Cancel a dialog without edits. Dock a page and an instrument and verify watch cleanup. |
| `value`, `input`, `data-frame`, `notebook-excerpt`, `chart` | `dna-kit/page.rs`. Bind `value`, `rows` or `object` through `Bound { anchor, address }`. Label and summary are optional where supported. | Show a stale value as stale, refuse a mismatched anchor, validate a write and show coverage on a partial table. |
| `rich-prose`, `scenario-picker`, `action-button`, `clock`, installed extension parts | `dna-kit/page/{reader,clock,extension}.rs` and `page.rs`. Publish text, scenario actions, reviewed procedure and clock slots `tick/rate/running/step/reset/stopped`. | Resolve a chip, preview a scenario, decline a macro, step the clock and refuse an unavailable extension safely. |

**Exit.** Each registered part has a descriptor, example and renderer. Publish new
blocks only as their mounts land. The CLI and page reject the same invalid slot, extra prop and illegal region
with a path to the problem. Missing optional capabilities have a visible fallback.

### U0.15a Expose worksheet, chart and print stages

**dc-5rng3** · Needs U0.15

*Built 2026-12-22 (dc-aj4f3):* a `grid` for a sheet that is not active, and the new block
`sheet-excerpt`, show the sheet live and read-only (`dna-grid/excerpt.rs`). Each has its own window
of cells and scroll position. A document takes one `grid`, which holds the cell editor, and any
number of excerpts. On a page a worksheet is 28rem high, or 60% of a lower window.

Register `SheetStage { sheet: Active | Fixed, provenance_tints, interactive }` through
`dna-grid/lib.rs`. Reuse `mount_with_tints`, `EditorSlot`, `paging.rs`, `objects.rs`,
`printing.rs` and the `Objects` watch in `dna-view-classic/lib.rs::chart_stage`. Select
the stage by `WorkbookSummary.chart_sheet` and the window's active sheet. Keep a static
excerpt read-only until explicitly focused. Bound tile interests to the viewport of each
mount. The public stage reports `Located` and handles reveal and print cancellation.

**Exit.** Using the registered stage on the preview page, scroll past the initial viewport, edit a cell, activate
a chart sheet, print a selection and cancel. Its companion follows selection without
stealing focus. Unmount releases viewport watches.

### U0.15b Expose Name Box and formula bar

**dc-p3yx5** · Needs U0.15

Extract the Bridge from `dna-shell/workbook.rs` as independent `name-box` and `formula-bar`
slots. Keep `dna-kit/formula_bar.rs::FormulaBar` and `dna-formula-ui/formula_field.rs`
on the one `EditSession`. Publish address/name resolution, expanded height, commit, cancel,
point callbacks, reference badges and the current caret. Only the focused mount registers
sheet picking. Detach its callbacks on blur or removal. Preserve draft, IME and selection
when a bar is hidden.

**Exit.** Navigate by name and address, edit at a middle caret, point on another sheet,
then cancel. A second layout without the Bridge still permits in-cell entry. Switching
back has no stale picker.

### U0.15c Expose sheet tabs and tab actions

**dc-86afj** · Needs U0.15, U0.08

Extract `SheetTabs { show_add, badges, context_menu }` in `dna-shell/workbook.rs` over
`WorkbookSummary.sheets` and `Selection.grouped`. Keep `sheet_rename.rs`,
`sheet_tab_menu.rs` and `dna-kit/dialogs/sheet_tabs.rs` bound to the opening workbook
and sheet. Permit the same component wherever a worksheet stage has focus. Handle tab
overflow, keyboard access and the reference picker without activating a different view.

**Exit.** Place the public tabs above the grid. Exercise +, Shift+F11, rename, context keyboard,
grouping and Undo. A delayed menu cannot rename the wrong sheet after a switch.

### U0.15d Expose the Strip as ordered status items

**dc-ukty1** · Needs U0.15 (U0.03 adds the StatusBar item when it lands)

Turn `dna-shell/workbook/status_bar.rs` and the adjacent markup into keyed items for
mode, flags, application text, selection aggregates, sheet view, zoom, calculation,
errors, RTD and agent state. Keep one `SelectionStatsOf` watch and one chooser. Zoom
uses the active sheet geometry. Keep Classic's required items and optional defaults.
Custom may move or omit the strip. Move essential refusal notices to the shell overlay
when their usual slot is absent.

**Exit.** Reorder figures, change the active selection and zoom, then omit the strip.
A failed edit still explains itself. Classic returns with its own choices, status and
one live statistics watch.

### U0.15e Expose page, panel and dialog mounts

**dc-ci23s** · Needs U0.15

`dna-kit/page.rs::PageRenderer` takes optional `PageInput`, `PageAuthor` and `PageScenario`.
Publish renderer modes and slot providers through `Registry`. Lift the existing App input
and draft bindings into reusable kit services or register them from `dna-view-app`.
Only authorized authoring gets handles. Extend `DockSpec` with an owned placement
identity. Route kit dialog families to a shared overlay with captured target, focus return
and teardown. Keep trust and mandatory review outside document-controlled slots.

**Exit.** A registered page runs a validated field without importing App, and a read-only
panel rejects the same write. Move a panel from right to bottom and cancel a dialog.
Prove no orphaned watchers, leaked drafts or bypass of review.

### U0.16 Make Classic a composition of public blocks

**dc-e65oi** · Needs U0.15a, U0.15b, U0.15c, U0.15d, U0.15e

`dna-view-classic/lib.rs` mounts grid, chart, docked and modal dialogs and printing itself.
`dna-shell/workbook.rs` fixes the Bridge, tabs and Strip and checks `view == "classic"`.
`dna-kit/paste_special.rs` and tab menus have similar gates. Extract the table's mounts
into the existing kit, grid and shell slots. Register them from the composition root.
Give `View` a public layout and contextual contribution hook in place of `deck_buttons`.
Classic declares a fixed validated layout and the Windows profile through this API.

`Registry::install_commands` runs once and `CommandTable::register` rejects duplicate IDs.
Move grid, print, paste and dialog installation out of Classic's per-view `commands` into
one shared registration. Extend `Context` and `When` with active block/focus eligibility.
Honor `cell_editor`, point picking across tabs, menu targets and clipboard focus. Restrict
by the actual surface and permission, never by faking a Classic ID. Move the chart-sheet
`Objects` watch and print cancellation into the public stage. Preserve `Fit`, `Located`,
`reveal`, focus return and workbook-scoped recovery actions.

**Exit.** Use the two public stage slots in Classic. Each registration occurs once. F2, paste, sheet
menus, dialog accept/cancel, chart selection and print work in each. A page-only layout
cannot type into the worksheet accidentally. Replay U1 cases without special test hooks.

### U0.17 Provide menus and toolbars for any view

**dc-n5uh3** · Needs U0.15

Extend `dna-kit/worksheet_menu.rs`, `dna-kit/view.rs`, `dna-skin-runtime/commands.rs`
and the shell's key routing. Reuse cell, object and tab menu targets. Add ordered
`CommandNode { id, kind, label, mnemonic?, icon?, command?, args?, children?, state?,
unavailable? }`. Kinds are menu, separator, button, toggle, split, list and editable combo.
A list binds choices and typed values. A split control distinguishes default action from
opening its menu. Leaves name a registered invocation or `{ owner, reason }`. Keep
placement IDs separate from command IDs. Resolve one state for every appearance.

Supply a roving focus index and open submenu path per mount. Alt or F10 enters the active
profile. Arrows, Home/End, Enter, underlined letters, Esc back one level, click-away and
focus restoration work by keyboard and mouse. Respect disabled items, checked/mixed states,
shortcuts, labelled separators, tooltips, toolbar overflow and accessible menu/toolbar roles.
A menu never steals IME, AltGr or text from a focused editor.

**Exit.** A sample nested menu and two toolbars invoke the same default and alternate actions
by keyboard and click. Narrow the window, trigger an overflow command and cancel a submenu.
The active cell and draft survive, and duplicate sibling mnemonics fail validation.

### U0.18 Start the shared Excel profile and ribbon renderer

**dc-asxai** · Needs U0.17

Grow `dna-view-classic/excel_key_tips.rs` into public profile data in `dna-skin-runtime`
read by kit renderers. Move the data out of the view so another view need never import it.
`dna-formula-ui/ribbon.rs` is the formula evaluation trace and stays independent.
Start with the existing paths, Home, QAT and placeholders for the remaining groups. Bind
`Bold` to `grid.bold` once. U2 completes and verifies the inventory. The initial built-in ID mapping exported in
U0.07 is part of this profile from the start.

Use `RibbonProfile { id, build, locale, evidence, nodes, tabs, contextual_sets, qat,
backstage, context_menus, legacy_paths }`. Index definitions by case-sensitive Office
`idMso`. Each `Placement { key, ref, parent, order, size, keytip, children }` names
a definition. `ControlDef` carries kind, label, image reference, state binding, visibility
condition, command and arguments or missing owner. Distinguish local/provider IDs and
namespace-qualified IDs from built-ins. Keep multiple placements for one definition.
Use a single resolved tree for paint, search, tips and the command export. Keep compatibility
paths such as Alt E S separate from visible tabs in that same profile.

**Exit.** Render a Home group as a public block. Alt H 1, click and Ctrl+B reach the same
registration and show the same state. An unsupported path says why. A draft profile copy can move
Bold without changing the Classic tree or its tips.

### U0.19 Define dna.view/1 and validate a complete document

**dc-dyh4q** · Needs U0.17

Add `ViewManifest` beside `SkinManifest` and `Page` in `calc-skin/declarations.rs`.
Extend `Document`, `validate` and `bindings` in `dna-skin-runtime/skin.rs` and
`apps/dnacalc/src/skin.rs`. This is a minimal workbook view with its own toolbar.

```json
{
  "schema": "dna.view/1",
  "id": "custom.ledger",
  "name": "Ledger",
  "stage": { "id": "main", "block": "grid" },
  "chrome": {
    "toolbars": [{
      "id": "format", "label": "Format",
      "items": [{ "id": "bold", "kind": "toggle", "label": "Bold", "command": "grid.bold" }]
    }],
    "bridge": ["name-box", "formula-bar"],
    "sheet_tabs": true,
    "status": ["mode", "aggregates", "zoom"]
  },
  "keymap": { "profile": "excel-365-win-en-us", "bindings": [] },
  "theme": { "base": "cockpit-light", "density": "working" }
}
```

| Field | Rule |
|---|---|
| `schema`, `id`, `name` | Required literal, stable `ViewId` with `custom.` plus a lowercase slug, nonblank display name. Reserve built-in, tool and shell IDs. Renaming preserves ID. |
| `stage`, `companion?` | Required `BlockRef { id, block, props?, bind? }` and at most one optional companion. A `page` block has `props.page` naming a local page. Blank uses an empty stack page. |
| `chrome?` | Defaults empty. Ordered `menus` of menu nodes, `toolbars` of labelled item lists, optional `ribbon` profile snapshot, `qat`, `bridge`, `sheet_tabs`, `status` and `context_menus` by target. Omitted regions stay absent. One active Alt profile. |
| `panels?`, `pages?` | Ordered `{ id, side, width_px?, content: BlockRef }` for right/bottom. Local page map uses existing `dna.page/1` trees. Page parts use `Bound`, with matching anchor and address required to write. |
| `keymap?`, `theme?`, `commands?`, `requires?` | Reuse `Keymap { profile, bindings }`, `KeyBinding { when, chord, command }`, `ThemeSettings`, `CommandSequence` and `Requirements.extensions`. Defaults are block keys, inherited Strand appearance and empty sequences/requirements. Scope local sequences to the instance. |

Parse with bounded bytes, depth, node and string counts. Reject duplicate keys and IDs,
unsupported schema, unresolved pages, cyclic sequences, invalid slots, unsafe chords,
bad contrast and unknown commands before replacing the live definition. Resolve installed
extensions by ID and version through existing trust rules. No embedded code, raw CSS,
authority, file paths or extra formula evaluator. A missing workbook binding renders a
specific unresolved read and disables the write. Report JSON path and cause.

**Exit.** The example and a page-only document round-trip through CLI and Studio. A bad
profile, missing page, reserved ID, recursive action, broken binding and forged trust
surface fail safely. The previous working view stays usable.

### U0.20 Mount multiple Custom instances in the live registry

**dc-z6mj9** · Needs U0.19, U0.15a–e

`ViewId(pub String)` is owned in `calc-session-types/target.rs`. It is `ViewSpec.title`
and `profile` that borrow static strings. `dna-kit/view.rs` stores `Rc<dyn View>` and
`dna-shell/workbook.rs` snapshots both the list and switch buttons at installation.
`Session::local<T>` is keyed by type alone. Repeating `install_commands` duplicates IDs.

In `dna-kit/{lib,view,session}.rs` accept owned titles and profiles and add a fallible,
reactive registry of validated entries keyed by ID and definition revision. Keep the
compiled install path. The preview root registers a single `CustomView` factory taking
`Rc<ViewManifest>`. Its `spec`, `fit`, `cell_editor`, `mount(Session) -> MountedView`,
`locate`, `reveal` and `cancel_interaction` delegate to public blocks. No view imports
the shell or another view. Register one argument-taking Custom switch command. Keep
built-in aliases. Rebuild document bindings atomically on install, edit or remove.

Key local state by workbook, view ID, mount slot and part ID. Keep several view instances
live. An arrangement can open a second allowed instance as the one companion using
`OpenCompanion { id }`. Suppress nested companions. Both can be visible together over the same session,
selection, edit draft and Undo history. Route input and chrome to the focused mount.
Scope DOM IDs, refs, watches, menu state, themes and key layers. Only one editor owns input.
Release watches and callbacks when removed, retain resumable local state on switch, and
clear book-specific state on replacement. Finish or preserve pending entry before switching.
Do not silently drop queued keys or a Notebook draft through `Session::show`.

**Exit.** Install two documents with the same local IDs and different themes and chords.
Run side by side, swap focus, edit in one and undo in the other. Rename, replace and remove
while open. No cross-trigger, lost draft, leaked watch, duplicate command or stale handler.

## Arrangements

### U0.21 Define dna.arrangement/1 and the presets

**dc-qalo9** · Needs U0.01

`Registry::views` currently gives registration order. Add `Arrangement` in
`calc-skin/declarations.rs` and a pure resolver in `dna-skin-runtime/skin.rs`.
The document describes presentation. The host supplies source and lock authority separately.

```json
{
  "schema": "dna.arrangement/1",
  "id": "accounts",
  "name": "Accounts",
  "views": ["classic", "custom.ledger", "app"],
  "first": "custom.ledger",
  "switch": true,
  "configure": true,
  "tools": ["explorer.dock"]
}
```

Require a stable ID, name, nonempty ordered unique `views: Vec<ViewId>`, `first` in that
list, and Boolean `switch` and `configure`. Optional `tools` is an ordered, distinct list
of registered dock commands, empty by default. Optional `include_installed` appends remaining
installed Custom IDs in stable installation order. Keep title and source metadata out of
identity. Reject duplicate or unknown references at save. At load report unavailable entries,
retain their references for repair and pick the first permitted usable entry when allowed.
If switching is disabled, pin `first` and suppress alternative entry points. The effective lock
is an installation property. A personal document cannot disable its recovery route.

| Preset | Result and exit |
|---|---|
| Default | `classic, inspector, notebook, map, app, forms`, Classic first, Explorer tool, include installed, switch and configure. Installing another view appends it once. |
| Classic only | `[classic]`, no tools or switching. Reopen directly on the grid with no view list. |
| Chosen | Preserve subset order and chosen first. Try Inspector then Classic, then `[custom.ledger]` alone. Only the selected stages open. |
| App only | `[app]`, no tools or switching. Show only the authored page and required safety UI. No grid, authoring or switch controls. |

**Exit.** Round-trip all presets and reorder without changing identity. Empty, duplicate,
missing-first and tool-as-stage documents get precise diagnostics. Test missing first and
last usable entry on both unlocked and locked installs.

### U0.22 Resolve deployment and personal settings before mounting

**dc-95izh** · Needs U0.21, U0.19

`dna-shell/workbook/studio.rs` persists a personal skin under `dna.workbook-skin/1`.
Extend the same profile adapter with `{ revision, views, arrangement }` under a distinct
`dna.workspace/1` key. Store validated documents and the chosen presentation together.
Use the WebView2 profile or browser origin, including serve. Preserve the last good value
on storage error, report unsaved changes and reload with conflict detection across windows.
A workbook save never writes the personal profile.

Pass trusted `Deployment { arrangement?, locked, bundled_views }` as startup data from
desktop `app.rs`, serve configuration or the packaged web root. A workbook, query string,
skin or imported JSON cannot supply that flag. Resolve once before showing any stage,
then on profile, book or registry changes. Publish `ResolvedArrangement { source, entries,
first, tools, can_switch, can_configure, locked, issues }` to `Session`.

1. An installed arrangement wins. If locked, hold its exact allowed set and configuration
   restriction. An unlocked deployment sets the starting arrangement. Only a user change explicitly
   made through Arrange for that deployment revision can amend it. An unrelated saved
   profile cannot override the installation.
2. Otherwise use validated personal settings, then Default. A broken unlocked profile
   offers repair and reset. A locked profile with no allowed usable view shows a recovery
   screen with reason, retry and close. Never flash Classic behind a locked App.
3. The workbook has lowest authority. Offer its suggestion separately even when the current
   choice is Default. A locked deployment cannot be widened. A temporary, explicitly
   accepted preview is reversible and never updates settings on its own.

**Exit.** Combine locked and unlocked installations, present and absent personal settings,
and conflicting workbook input on all page carriers. Check the first painted stage, menu order, configuration rights,
restart, unavailable storage, corrupt data and removed views. A file cannot unlock or trap.

### U0.23 Turn workbook preferences into reversible offers

**dc-vvu5q** · Needs U0.22, U0.20

`Session::choose_opening_view` currently auto-opens a usable preferred App via
`ViewPartFacts.preferred` and `Surface::can_open_preferred`. Change that behaviour and the
opening cases in `apps/dna-shell/tests/session.rs` explicitly. Keep the validity and opaque
part checks. Read a legacy `preferred` as a suggestion to open that view, retaining allowed
alternatives. The Forms maker `PreferView` control must say what the recipient will see.

Use the existing `urn:dnacalc:views:v1` part, `ViewDocumentFacts { id, view, sheet, schema,
body }` and `PresentationChange::{CreateDoc,PatchDoc,RemoveDoc}` for a workbook-wide
arrangement declaration and optional referenced Custom documents. Reserve a view tag for
the arrangement and use the Custom ID for each view document. Use one arrangement per book.
Prefer the explicit declaration over legacy `preferred`. Keep unknown versions opaque on save.
Extend `calc-skin-host/{query,batch}.rs`, `dna-kit/session.rs`, `dna-view-app/lib.rs` and
Studio's `TryOnPayload` handling. Isolate file IDs from installed views, require explicit
rename on collision and refuse ambiguous sources.

Show source, name, proposed list, first view and missing requirements before Try-On.
Never let the file suppress configuration, close the return path or silently rebind keys.
Esc/Discard restores the exact prior layout, focus and active stage. Recheck workbook and
view revision on Keep. Keep for me explicitly copies into personal settings. Keep for file
writes a suggestion through a previewed presentation batch with `expect_view_rev`. A later
recipient still decides. Switching books cancels a preview.

**Exit.** A valid preferred App opens on Classic with an offer under Default. Try it,
discard it, accept a personal copy and reopen. Keeping for file advances view only and
Undo restores the old document. Test legacy, opaque, corrupt, stale and lock-conflicting files.

### U0.24 Enforce entry and build the title-bar menu

**dc-u103c** · Needs U0.22, U0.20

Replace the button row and captured list in `dna-shell/workbook.rs` with a reactive menu
button labelled `Classic ▾` or `Custom · Ledger ▾`. Use an accessible expanded state,
checked current item, order from the resolver, separate tool actions, then **New Custom
view…** and **Arrange views…** when allowed. Provide arrows, Home/End, type-ahead,
Enter, Esc, click-away and return focus. On one view omit the list. Keep Arrange in
File > Options and the shell settings command for a view without File unless locked.

Use one checked `Session::request_view(id, cause)` before `show`. Apply the same decision
to direct App links, `view.<id>`, `view_requests.rs` macro switches and Back, search,
keymap, Studio restore, companion, dock commands and fallback links. Reject disallowed
requests before changing sheet or selection. Keep D12 `Ctrl+Alt+1…4` and `Alt+Shift+1…5`
for allowed built-ins, preserve AltGr and Excel's Ctrl+Alt+5. Custom views take no reserved
digits. A dock command leaves the current stage checked. A switch must not discard pending
edits, steal modal focus or add history.

App returns directly to Classic where allowed. For a subset without Classic, give a way
back to the previous allowed stage or Arrange. In a single unlocked App keep the settings
escape. A packaged locked App-only window has neither switch nor author controls. Missing
App content offers only permitted actions, including retry or close.

**Exit.** Mouse, keyboard, search, macro and direct links agree for each preset. With
switching disabled, a forbidden macro naming another sheet leaves the old selection intact.
Single-view mode has no list. Locked App cannot reach Classic or Forms through any route.

### U0.25 Configure views and protect Classic's look-only boundary

**dc-ukuui** · Needs U0.23, U0.24

Extend `dna-shell/workbook/studio.rs`, `dna-kit/session.rs` and `dna-strand` resolution.
Arrange lists installed entries with inclusion, order, first, switching, tools, reset and
source/lock reason. Preview changes before applying. Support import, export, duplicate,
rename and remove. If removal would orphan a layout, offer to choose a replacement first.
Preserve the previous valid state on cancel. Register New and Arrange as shell commands.

Studio currently installs sequences and bindings session-wide. Even `view_setting` can
read a file skin. Compute an effective layer for the active instance. In Classic accept
only permitted theme, type and density settings after contrast checking. Ignore and
explain structural, page, keymap, sequence, pin and semantic overrides, including from
existing stored skins. Offer conversion into Custom without deleting original data.
In Custom apply validated overrides after safety/editor/component bindings and before
view/shell defaults. Scope each style to its surface. Reuse the existing Try-On banner.

**Exit.** Arrange and restart into each preset, reset to Default and cancel a removal.
Try `docs/guide/skinning/examples/calm-review.dnaskin.json`. Classic keeps Excel keys,
panels, status, trust and authored formatting. A Custom copy can bind the shortcut.
Switching back leaves no binding or style behind.

### U0.26 Ship Retro as the default Custom document

**dc-ellhu** · Needs U0.20, U0.06, U0.24

Supply one `dna.view/1` starter alongside the public profile data. Run it with the normal
Custom factory. Reuse `CommandNode`, grid, Bridge, tabs, status and the existing dialog
families. Verify order, separators, submenu letters and shortcuts against a public
pre-ribbon Excel for Windows reference. The inventory below gives the initial groups
and a concrete action per menu. Letters are top-level access keys.

| Menu | Contents in groups | Smoke action |
|---|---|---|
| File (F) | New, Open, Close / Save, Save As / Page Setup, Preview, Print / recent, Exit | Print opens `classic.print-preview`. |
| Edit (E) | Undo, Redo / Cut, Copy, Paste, Paste Special / Fill, Clear, Delete / Find, Replace, Go To | `classic.find` opens Find. |
| View (V) | Normal, Page Break Preview / Toolbars / Formula Bar, Status Bar / Zoom | Toggle `shell.toggle-formula-bar`. |
| Insert (I) | Cells, Rows, Columns, Worksheet / Chart, Function, Name / Comment, Hyperlink | `grid.insert-worksheet` inserts before. |
| Format (O) | Cells / Row, Column, Sheet / AutoFormat, Conditional Formatting, Style | `classic.format-cells` targets selection. |
| Tools (T) | Spelling, checking / Protection / scenarios, Goal Seek / Macro, Add-Ins / Customize, Options | Macro opens `macro.review` without executing. |
| Data (D) | Sort, Filter / Form, Subtotals, Validation / Text to Columns, Consolidate / Group, Pivot, external data | `grid.toggle-filter` changes the selected list. |
| Window (W) | New Window, Arrange / Hide, Unhide / Split, Freeze Panes / open windows | `grid.freeze-panes` uses the active cell. |
| Help (H) | Help, keyboard and product information | Open the keyboard shortcut reference through `shell.help`. |

The **Standard** bar groups file and print actions, spelling, clipboard and Format Painter,
Undo/Redo, links, AutoSum, sort, chart, zoom and Help. The **Formatting** bar groups font
and size combos, `grid.bold`, `grid.italic`, `grid.underline`, alignment and Merge,
number formats and decimals, indent, borders, fill and font colour. Bind chosen values
through typed command arguments, show mixed selection as blank or indeterminate and use
split-button last choice only where supported. View > Toolbars toggles each row. Retain
missing entries disabled with an owner and reason. Resolve Alt letters here before any
legacy ribbon paths. No Retro-specific handler may edit a cell.

**Exit.** Start Retro without code changes, open all nine menus by mouse and mnemonic and
run the listed actions. Verify both bars, including combo, split, pressed state, overflow,
hide/show, Esc and undo. Run beside another Custom while Classic stays unchanged.

### U0.27 Create views from Retro, Excel Ribbon or Blank

**dc-x7czy** · Needs U0.25, U0.26, U0.18

*Built 2026-12-22:* `dna_skin_runtime::starters::Starter` holds the three, and the Studio
(`dna-shell/workbook/studio.rs`) offers them, with a name, an export and a file to open.
`RibbonProfile::snapshot` copies the ribbon with a revision, and `ribbon::renewal` says when the
profile has another one. The block `ribbon` draws a view's tabs, and Alt follows them. "Include my
Excel customizations" is shown but cannot be used until DNA Calc reads Excel's settings
(dc-8fl4w). A change to a view is made in its JSON text.

In Studio's New Custom view dialog offer Retro selected, Excel Ribbon and Blank. Request
name, allocate a unique stable ID, deep-copy the chosen template, validate, preview and
save into the profile. Snapshot the public built-in ribbon with its resolved definitions
and placements, excluding private callback tokens and personal files. Offer the same
profile's new revision explicitly when available. A copy may rearrange or replace every
block. Update inclusion and first choice only through the resolver. Support cancel and
export for editing outside the app.

**Exit.** Create all three without restarting. A renamed Excel Ribbon copy reorders Home
and hides the grid, Blank grows a page, Retro still works and a fresh Classic and second
copy retain the original groups. Reopen and switch between them.

### U0.28 Publish the catalogue and four schemas

**dc-ceqxn** · Needs U0.06, U0.19, U0.21, U0.16

Extend `docs/guide/skinning/src/` and its examples. Generate a versioned catalogue from
U0.07 and U0.15, including placement rules, props, slots, type examples, commands, state
bindings, availability, keyboard priority, permissions, validation errors and a minimal
working document per region. Publish JSON Schemas for `dna.view/1`, `dna.arrangement/1`,
`dna.skin/1` and `dna.page/1` from `calc-skin/declarations.rs` with shared definitions,
defaults, aliases and discriminators. Record which constraints require semantic validation.
Wire the existing `dnacalc skin validate <file> --workbook <book> --json` to the same data
and `ResolveBound` checks. Do not link the CLI to a UI renderer.

**Exit.** Validate shipped examples and starters with both schema and runtime. Missing
component, bad prop, invalid chord and mismatched anchor identify the offending path.
A new command, slot or variant missing from the export fails the catalogue check.

### U0.29 Enforce the public composition boundary

**dc-bvceo** · Needs U0.28, U0.18, U0.16

`tools/xtask/architecture.json` already excludes `dna-shell`, sibling views and hosts
for the named views. Extend `tools/xtask/src/arch.rs` to require coverage for every future
`dna-view-*` and retain the level-0 ceiling. Make `dna-view-classic` a small declarative
registration through a public kit entry. Check its allowed imports and registration form
with the existing source reader. Validate the actual layout, profile, contextual hooks,
commands and slots against the catalogue, including references added in shell composition.
Reject an ad hoc control, raw DOM, direct host call, undeclared module or private renderer.
U3 finishes the separate carrier check when replacement providers work.

**Exit.** Classic loads solely from the public catalogue. A new unchecked view dependency,
a Classic-only helper, unknown command or hidden shell button each fail a deliberate
negative fixture. Public Retro and Classic pass the same layout validation.

### U0.30 Prove the published blocks suffice

**dc-udmtf** · Needs U0.28, U0.27, U0.29

Give a fresh agent only `docs/guide/skinning`, the exported catalogue, schemas, validation
command and sample workbook. Ask for a named view with a bound input and output, toolbar
and a shortcut, plus an arrangement selecting it. Capture the documents as guide examples.
If source reading or a special route is required, fix that gap in the public resource.

**Exit.** Import unchanged in the browser, on WebView2 and serve. Edit the input, read
the recalculated result, use the shortcut and undo in Classic. No product-source access,
compiled customization or private handler is needed.

**U0 exit.** Show the same contract suite on four carriers, the shared-window evidence,
public-block check, catalogue-only example, simultaneous Retro and Excel Ribbon Custom
instances and each arrangement including the single Custom and locked App cases.

## U1 · Verify the existing Classic changes

**Built and paused for use.** Bundle the four commits together once and use one Classic
smoke run for all four when the host is free. Keep these beads open for that evidence
and the slow burst case. No second implementation or dependency on U0 is needed.

### U1.01 Verify caret, entry order and editing modes

**dc-kiafv**

`b5aa65f36` parks the in-cell editor, accepts composed text in `dna-grid/grid_text.rs`
and orders entry through `dna-kit/session.rs`, `dna-skin-runtime/client.rs` and
`dna-formula-ui/formula_field.rs`. `classic-typing` already includes one unpaced burst
and `Action::Typed` at 33 ms. Retain both. Add the slow burst case alongside them using
the same harness, with a deliberately slow commit/redraw and no per-cell waits.
Include the owner's `1 Enter 2 Enter =a1+a2 Enter`. Record any slow case separately.

**Exit.** A1:A3 show 1, 2, 3, active A4, Ready, no draft or extra history. Existing bursts
still end at A8 then C4 with the exact expected entries. `classic-editor-at-caret`,
`classic-text-without-key` and `classic-enter-edit-point` verify middle insertion across
redraw, IME and F2/arrows in the cell and formula bar against Windows Excel.

### U1.02 Verify scrolling and resizing

**dc-necv1**

`39d960e0f` added logical `Span` and `Position` in `dna-grid/paging.rs` with
`scrollbars.rs`, `axis_resize.rs` and grid pointer capture. A drawn window remains
bounded. Wheel and scrollbar movement no longer need to end at its boundary.

**Exit.** Record `classic-wheel-whole-sheet` and `classic-resize-either-side` in the same
run. Check travel beyond row 36 without moving the active cell, keyboard reveal, both
sides of a divider, live guide, release across redraw and Esc. Retain the existing
scale and heading-selection expectations in the regression inventory.

### U1.03 Verify New Sheet and the expanded tab menu

**dc-e0v7r**

`24ff256d3` added `grid.new-worksheet` after the active sheet, kept
`grid.insert-worksheet` before it and wired the menu through `dna-shell/workbook.rs`,
`workbook/sheet_tab_menu.rs`, `dna-kit/dialogs/sheet_tabs.rs` and `calc-skin-host/batch.rs`.

**Exit.** Record `classic-new-sheet-button`, `classic-tab-menu` and existing Shift+F11
coverage. Check name, position, activation and Undo, menu order, move, hide, unhide,
Select All and delete. Create a copy and Tab Color still give explicit refusals at this
baseline. Their implementation belongs to U0.09 and U0.10.

### U1.04 Verify selection figures, sheet views and zoom

**dc-a8h40**

`3d1ada23d` wired `query::SelectionStatsOf { areas }` to `calc-skin-host/selection_stats.rs`
and `dna-shell/workbook/status_bar.rs`. Mode flags, figure chooser, Normal, Page Layout,
Page Break Preview and the zoom slider have controls.

**Exit.** Record `classic-status-figures` and `classic-status-views`. For 1, 2, text, 6
and a blank check Average 3, Count 4, Sum 9, optional numerical count 3, minimum 1,
maximum 6. Check the selected view and zoom 100 → 110 → 100. Macro recording and
application status are separate from these cases.

**U1 exit.** Attach the bundle identity and the four outcomes from the shared run,
including slow typing. An actual failed case stays open. Future cross-carrier regression
coverage does not expand this paused run.

## U2 · Complete Classic against Windows Excel

### U2.01 Complete the Excel control inventory and key tips

**dc-xsjc1** · Needs U0.06, U0.18, U0.16

Extend U0.18 from `dna-view-classic/excel_key_tips.rs`. Use Microsoft's
[Office Fluent identifiers](https://github.com/OfficeDev/office-fluent-ui-command-identifiers)
for names. Record the observed Windows Excel build, locale, options, workbook context,
width and screenshots or key observations separately for placement, shortcuts and visibility.
Each built-in tab, group and control uses its exact `idMso`, e.g. `TabHome`,
`GroupClipboard` and `Bold`. Never derive the ID from a caption. Track missing evidence
explicitly. Add-ins and user groups get distinct scoped identities.

Resolve in one place. Start with the immutable build profile, apply eligible workbook and
provider trees in stable load order with their contextual and `startFromScratch` rules,
then the user's saved placements and visibility for matching targets. Resolve insertions
within their declared parent, preserve source order at a shared anchor, reject cycles
and retain unresolved references with a diagnostic. Apply context and capability state
last. Check conflicts against Excel captures, including hidden tabs, absent anchors and
provider unload. Keep original data for reset and export.

`Keymap` currently stores one static tip slice. Build an owned prefix tree per resolved
profile. Retain `Group`, `Command`, `CommandGroup`, `QuickAccess` and `NotModelled`.
Recompute on customization, context and invalidation. Preserve exact built-in paths,
explicit custom keytips and measured Excel collision choices. Alt/F10 enters, Esc backs
out, arrow/Tab traverse and the badges follow the rendered control or overflow menu.
Keep Alt+Q and legacy paths. Remove DNA-only substitutions from Excel key paths.

**Exit.** Compare ordered IDs, captions, groups, paths and availability with the captured
profile. Every live leaf resolves to one invocation, every missing command reports its
owner. Replay prefixes including Paste Special, disabled paths, contextual changes and
a collision after customization. No second tip table.

### U2.02 Render Home and replace the button row

**dc-coi23** · Needs U2.01

Use the public ribbon in `dna-kit/view.rs` and `dna-shell/workbook.rs`. Remove the fixed
file/action buttons and flat per-view Deck. Render Home's Clipboard, Font, Alignment,
Number, Styles, Cells and Editing groups in profile order. Use `dna-kit/dialogs`,
`paste_special.rs`, `dna-grid/lib.rs` and the same command state for launchers, split
menus, galleries, combos and toggles. Bind font, size, colour, borders, number formats,
wrap, merge, Insert/Delete (including Insert Sheet), sort/filter, AutoSum and Find.
Missing actions remain identified and disabled. Start from the clean profile in Classic.

**Exit.** At matching widths compare every Home group and its collapse order. Click and
key-tip each live control on suitable selections. Check invocation, effect and history,
including mixed formatting, dialog cancel and insertion before the active sheet.

### U2.03 Complete the remaining tabs, contextual groups and search

**dc-sei2d** · Needs U2.02

Use `View` contributions and the same public profile for Insert, Page Layout, Formulas,
Data, Review, View and Developer and all further tabs visible in the captured build,
including Draw and Help where applicable. Respect default hidden tabs. Add contextual
sets keyed by selected table, chart, drawing and other recorded target kinds. Extend
`dna-shell/workbook.rs` search and `dna-kit/session.rs` to list current reachable commands
and locations. Preserve existing `dna-grid/printing.rs` and dialog families. Active-tab
changes must not steal a draft or leave invisible key tips. Ctrl+F1 folds the ribbon.

**Exit.** Walk every captured tab, select then deselect a table and chart and check the
group and tip changes. Drive every live leaf by a generated smoke action with a suitable
fixture. Alt+Q resolves the same actions as the controls. Record missing leaves separately.

### U2.04 Build File backstage on the existing file routes

**dc-wunvo** · Needs U0.24, U0.16

*Built 2026-12-22:* `dna_kit::files` holds the one set of commands (`file.page`, `file.new`,
`file.open`, `file.save`, `file.save-as`, `file.print`, `file.close`, `file.options`). A program
or page passes what it can do in a `Carrier`. The File page is `dna-shell/workbook/file_page.rs`.
A browser page cannot write to the file a workbook came from, so Save says so and Save As
downloads a copy. New asks the host for an empty workbook (`BlankWorkbook`, contract 1.11). A page
shows one workbook, so New, Open and Close replace it after the review of unsaved work.

`dna-calc-preview/src/bin/dna-calc-preview-web.rs` registers `file.open`, `file.save` and
`file.save-as` on desktop, and `file.download-copy` plus a browser input elsewhere.
Unify the public command IDs with capability-specific adapters. Put New, Open, Save,
Save As, Print, Close and Options in File. Keep the file chooser behind a user gesture.
Use `dna-kit/workbook_open.rs`, `CloseSummaryOf`, `dna-grid/printing.rs`, desktop
`app/{files,closing}.rs` and the current `SaveCopy` reply. Preserve unsaved draft, macro,
App and recovery review. A download must not claim to have replaced the original.
Keep Arrange available when permitted and Options reachable in single-view mode.

**Exit.** Run New → edit → Save As → reopen → Print → Close by mouse and keys. Confirm
cancel at open, overwrite and close preserves edits. Denied printing and unavailable
native Save identify the limitation. No raw file input in the command row.

### U2.05 Give the QAT real slots

**dc-sun2w** · Needs U2.01, U2.04

`dna-kit/session.rs::quick_access_command` resolves Alt digits through key bindings.
Replace that lookup with ordered `QatPlacement { key, ref, args, separator, scope }`
in the resolved profile. Start with Save, Undo and Redo. Respect shared and current-book
slots, reorder, overflow and the Excel placement choice. Derive displayed tips and
Alt+1…9 from the same visible order. Recompute when providers disappear. Keep Ctrl+Z
and Ctrl+Y independent of toolbar customization.

**Exit.** Move Redo to the first slot, insert a separator and hide an action. Compare
Alt digits to Excel and invoke with keyboard and mouse. Switch books and verify local
controls disappear while the shared order and history remain correct.

### U2.06 Read and write Excel.officeUI and .exportedUI

**dc-8fl4w** · Needs U2.01, U0.01

The shared parser is `calc-doc/ribbon.rs::RibbonDocument`, used by `calc-host-vba`
and `calc-com-host`. It supports 2006/2009 RibbonX and saved toolbar relationships.
It skips unknown children and drops qualified attributes. Extend its bounded XML reader
and writer for a lossless user customization document, keeping add-in callbacks separate.
Use [MS-CUSTOMUI2](https://learn.microsoft.com/en-us/openspecs/office_standards/ms-customui2/daabc2cd-b3f5-4d32-9099-95d705f70f35)
and actual Excel exports. Start with the owner's complete live file.

```xml
<mso:customUI xmlns:mso="http://schemas.microsoft.com/office/2009/07/customui"><mso:ribbon><mso:qat/><mso:tabs><mso:tab idQ="mso:TabDrawInk" visible="false"/></mso:tabs></mso:ribbon></mso:customUI>
```

Resolve element namespaces and QName-valued `idQ`, `insertBeforeQ` and `insertAfterQ`
in scope. Map the Office URI plus `TabDrawInk` to that built-in, independent of prefix.
Retain other URIs, `id`, `idMso`, custom IDs, ordering, labels, icons, visibility,
`insertBeforeMso`, `insertAfterMso`, tabs, groups, controls, separators and
`qat/sharedControls` or `documentControls`. Distinguish an empty QAT element from a
reset by comparing Excel output. Preserve unknown nodes, attributes, namespace bindings
and relative positions as inert data. Refuse malformed, over-budget, ambiguous or unsafe
input before applying. Do not execute callbacks from settings.

Keep the retained tree on the host. Expose `ReadCustomization { format }` with bytes and
`WriteCustomization { base, edits, format }` via `calc-skin/wire.rs` and `calc-skin-host`.
Return `{ revision, patches, diagnostics }` or bytes for download. Apply only edited
properties on export, preserving opaque content. If safe round-trip is impossible, refuse
overwrite. No page dependency on CalcDoc.

**Exit.** Both formats read and write. The sample hides Draw alone, even after changing
the prefix. An actual Windows Excel export with a hidden tab, custom group of built-ins,
renamed item and QAT change renders correctly. Export back, import in Excel and compare
order, commands, visibility and QAT. Unknown XML survives unrelated edits. Bad XML leaves
the last working state.

### U2.07 Apply and save personal Office settings safely

**dc-vmj0r** · Needs U2.06

Add the file adapter to desktop `app/files.rs` and use the same profile and byte route
from preview and serve. On Windows read `%LOCALAPPDATA%\Microsoft\Office\Excel.officeUI`
on startup when present. Start from defaults when absent. Show parse errors and retain
the last good version. Apply deliberate personal changes to the DNA Calc profile and record
the imported base revision. Detect external edits before replacement and offer reload
or export. Explicit Save to Excel.officeUI writes through a temporary file with backup,
replace and recovery. Never write the live file at startup or from a workbook. Every
platform can import and export both file types via chosen files. Do not export a provider's
session tokens, callback code, deployment rules or a Custom layout.

**Exit.** Using a disposable Windows profile, verify initial Draw visibility, restart,
explicit write and Excel reread, changed-on-disk conflict, permission failure and backup
recovery. Verify browser and serve upload/download round trips without filesystem access
from portable code.

### U2.08 Implement Customize Ribbon and Customize Quick Access Toolbar

**dc-gfmgq** · Needs U2.07, U2.05, U2.03, U0.25

Extend `dna-kit/dialogs` and File > Options. Use one `CustomizationDraft { base, scope,
patches, selection }` with preview, OK, Cancel, Reset and Import/Export. Match Microsoft's
[Customize Ribbon](https://support.microsoft.com/en-us/office/foundations-experiences/customize-the-ribbon-in-office)
and [Customize QAT](https://support.microsoft.com/en-au/office/customize-the-quick-access-toolbar)
workflows. Present command categories and the ordered destination tree. Support show/hide,
move, rename, New Tab/Group, add/remove in custom groups, icon selection, QAT scope,
position and separators. Enable only operations Excel permits. Confirm replacement of the
combined customization before import. Reset one tab or all as appropriate. OK recomputes
placements, tips and search in one step. Cancel restores the original. No workbook Undo
for personal preferences.

**Exit.** Build the U2.06 example through both dialogs. Illegal edits to built-in groups
are disabled. Cancel, reset, keyboard navigation, restart and Excel reimport reproduce
the expected ribbon and QAT without affecting another profile.

### U2.09 Compare the full Classic window with Excel

**dc-4lavo** · Needs U2.08, U0.29, U1.01, U1.02, U1.03, U1.04

Use `dna-strand`, `dna-calc-preview/web/css/workbook.css`, `dna-shell/workbook.rs`,
`dna-kit/{dialog,dialogs,worksheet_menu}`, `dna-grid/{cell_menu,object_menu}.rs` and
`dna-kit/recovery.rs`. Finish density, focus, light/dark, scaling, collapsed groups,
Name Box, formula bar, grid, tabs, mode, flags, macro recording indicator, status choices,
zoom, menus and dialog layout. Keep extra DNA readouts off by default. Make recovery
reachable without a permanent bar across views, preserving restore, discard and crash
evidence. Reuse dc-971p.74 and `tools/xtask-harness/src/app_paint.rs` for grid comparison.

**Exit.** Compare screenshots and keyboard walks side by side with Windows Excel at matched
sizes and scale, including context menus, Format Cells, Paste Special, Find, Name Manager
and Page Setup. Inspect light/dark and narrow windows. Recovery survives switching and
resolves once. List remaining visual or behavioural differences by control.

**U2 exit.** The clean profile matches the captured tabs, groups and Alt paths. Every
live control performs its demonstrated action. Excel accepts the customization round trip.
Report disabled, missing and unverified controls separately from parity.

## U3 · Connect real macro and add-in UI

### U3.01 Enable reviewed workbook VBA on the worker and serve

**dc-5rokn** · Needs U0.01

*Built 2026-12-22:* every carrier calls `SkinHost::start_file_macros` with a `MacroCarrier`.
A page offers Off and Guarded only. The operator's `--macro-level` is a pin; without it a
served page starts Off. An upload of unknown origin runs reviewed procedures, never its
open events. The rest of this section describes the state before that change.

`calc-skin-host/macros.rs` gates file projects on `desktop`. Desktop starts
`start_desktop_macros`. The browser bootstrap and `dnacalc/serve.rs::open_skin` lack the
equivalent policy and project setup. Generalize that initialization in place. Bind
`MacroPolicy`, `FileOrigin`, `ProjectGrant`, `FileMacros` and `MacroReview` to each
attached workbook. Respect the serve operator's pinned level and web restrictions.
Keep Off off. Offer eligible code through `dna-shell/workbook/macros.rs`. Give the
shown book a VBA scope in the runtime for plain books as well as macro books so
`ActiveWorkbook`, OnKey, OnTime and OnUndo from add-ins see the correct window.

**Exit.** Open an authored file with macros off, then with an allowed grant. A reviewed
procedure changes the shown cell only on the allowed run. Two served books retain their
own scopes when focus changes. A page cannot override a pin or a denied file origin.

### U3.02 Suspend and resume a running macro for a surface answer

**dc-3uddm** · Needs U0.02

*Built 2026-12-22:* a reviewed macro parks at its prompt on CalcVBA's VM3 with no loan held
(`calc-skin-host/waiting_macro.rs`); the answer continues the same activation once and the
reply to the run is sent when it ends (`Connection::handle_later`). While it waits every edit
is refused and reads go on. A prompt inside an event handler waits too, whether a macro, a
page's edit or opening the workbook raised it, and so does one in a macro started by OnTime,
OnKey or OnUndo. The host keeps the events that come after it in Excel's order. A handler that
can cancel its event (BeforeClose, BeforePrint, BeforeSave, BeforeDoubleClick), a `WithEvents`
application handler, `Application.Run` and another workbook's handler still get the typed refusal.
The rest of this section describes the state before that change.

`calc-vba/dialog.rs::DialogAnswers` and `calc-host-vba/command.rs` support headless
answers. `dnacalc/cells.rs` fills answer tables and sets interactive handlers to None.
The synchronous `Connection::handle` and `WireSession::handle_text` cannot wait for a
future worker message while holding the command. Follow HOST_LAYERS §5.8 and D3.

Extend the existing CalcVBA activation and `calc-skin-host/macros.rs` run path with
`Waiting { surface_id, parent_request, frame, continuation }`. Yield to the owner loop,
release loans, publish the request and resume the same activation once. Preserve budget,
grant, event order and macro checkpoint. Admit answers, cancellation and necessary
child calls only. Keep the original request pending until the final `MacroRun`. Use a
constrained desktop pump only as a transition. No busy wait, worker blocking or rerun
from the start. Until suspension is supported return a typed refusal on that carrier.

**Exit.** A macro writes before and after two prompts. While waiting the page remains
responsive and a foreign edit cannot enter. Answer once, cancel, disconnect and repeat
under debug. Check one execution of each side effect and no stuck modal state.

### U3.03 Present MsgBox, InputBox and Application.InputBox

**dc-6jmhe** · Needs U0.02, U3.01, U3.02, dc-0xmyb

*Built 2026-12-22:* `dna-kit/dialog/prompt.rs` presents the three prompts over every view
(`mount_prompts`). The host reads an `Application.InputBox` entry by its `Type`
(`calc-skin-host/application_input.rs`), so a wrong kind keeps the box open. While the box
is open, `dna-kit/range_pick.rs` writes the cells picked in the grid into it, without changing
the host's selection. The values and messages are Excel's for each `Type` (dc-6jmhe).

Connect U0.02 prompts to `dna-kit/dialog/{model,frame}.rs` and
`dna-shell/workbook/macros.rs`. Preserve title, text, default button, icon, help and
return codes including the VBA-supplied title tracked in dc-0xmyb. Distinguish VBA
string InputBox from Application.InputBox. Validate type masks and typed answers on the
host. For Type 8 temporarily allow grid range picking through `dna-kit/formula_bar.rs`,
preserve the old draft and return a qualified range. Restore focus and selection after
cancel. Surface prompts outside view-provided chrome.

**Exit.** A real workbook macro consumes Yes/No/Cancel, default and empty text, a number
and a picked range in desktop, browser and serve. Invalid type stays in the dialog.
Repeat under an attached debugger on a capable host, including after Continue.

### U3.04 Present macro file pickers and alerts

**dc-39cqo** · Needs U3.02, U3.01, U2.04

*Built 2026-12-22 (dc-2qcff), the host half:* `GetOpenFilename` and `GetSaveAsFilename` in a
macro a page runs open a file prompt (contract 1.10). The page sends each chosen file with
`GrantFile` and answers with the handles it gets. The macro finds the files in a file system of
its own (`calc-skin-host/file_grants.rs`) that holds nothing else and takes no other write. A file
it writes under a granted name goes back to that page as `Message::FileWritten`. Deleting a sheet
that holds a value asks through `SurfaceBody::Alert` while `DisplayAlerts` is on.

*Built 2026-12-22, the page's half:* the dialog is `dna-kit/dialog/file_prompt.rs`. It opens the
browser's chooser, or takes a name, and gives a name without an extension the chosen filter's. A
file the macro writes is downloaded. Not built: `Workbooks.Open` of a granted file, and saving a
workbook from a macro (`Save`, `SaveAs`, `SaveCopyAs`), with its question about overwriting.

Extend `calc-vba/dialog.rs`, `calc-skin-host/macros.rs`, the kit dialog frame and U2's
file adapters. Route GetOpenFilename, GetSaveAsFilename and confirmation through the
same inbox. Keep filters, multi-selection, title, default and cancel. Map a browser
choice to granted content in the host's file namespace. Do not fabricate a native path.
Enforce `DisplayAlerts` defaults in the runtime. A suppressed alert never suppresses
a trust or permission card.

**Exit.** Run accepted, cancelled and denied file choices on each carrier, including a
multi-select and save suggestion. Read back an allowed selection. Verify overwrite
behaviour with alerts on/off and refusal without a required grant.

### U3.05 Present UserForms through the shared shell

**dc-11uqe** · Needs U3.02, U3.01, dc-3ir9d

Every form runs on CalcForms, and the page shows it: `web/userform.js` has the window, and
`calcforms.js` draws in it. Messages about forms go on a separate channel (`@form`). Adapt `FormWindow`/`FormView` and the control work in dc-3ir9d and dc-v5vv1
to the surface protocol. Render with kit controls, stable instance IDs, tab order,
default/cancel buttons and modeless focus. Keep event and value ownership in CalcVBA.
Replace last-active-page routing with the requesting window. Remove the separate serve
renderer and duplicate desktop presentation once the route works.

**Exit.** Show an authored modal then modeless form, edit a control, click a button,
receive events once, cancel, hide, reopen and unload. Check two windows, nested prompt,
debug Continue and close during Show. No stray form or duplicate input.

### U3.06 Expose Debug VBA and break state

**dc-ketl7** · Needs U0.02

`dna-calc-desktop/{app,vba_debug}.rs` and `SkinHost::begin_vba_debugging` already support
`--debug-vba` and DNA Kode attach. Add a capability-gated Debug VBA command, `DebugState`
with off/running/stopped-in-run/stopped-in-calculation and session identity, and a
persistent stopped indicator in `dna-shell/workbook/macros.rs`. Follow the active book
on switch and surface errors through the same dialog path.

**Exit.** Enable from Classic, attach to the visible workbook, hit Stop, Continue,
edit code, detach and reopen. The indicator tracks that workbook only. Unsupported
carriers explain the missing debugger and still run eligible ordinary VBA.

### U3.07 Admit an entry at macro Stop without replaying forbidden commands

**dc-027l7** · Needs U3.06, dc-zbe05

Desktop `request_in_vba_break` and `refusal_in_break` distinguish `Stopped::InRun`
from `InCalculation`. Use `HostSession::enter_in_break_mode` via the lent stopped
session for allowed entries. Keep recalculation pending until return. Reconcile the
page's pending entry and macro frame. Reuse dc-zbe05 for commands Excel ignores during
a calculation stop. Never issue a second borrow or queue a refused format action for later.

**Exit.** Restore the deleted Stop-entry scenario through the installed app. At a macro
Stop the new entry is visible immediately and calculates on return. At a calculation
stop typing and Bold do not change the workbook during or after Continue.

### U3.08 Serve macro printing and AutoFit through the page

**dc-rti9g** · Needs U3.02, U3.01, U0.15a

*Built 2026-12-22:* `Range.AutoFit`, `Worksheet.PrintOut` and `PrintPreview` in a macro a page
runs wait for the page (contract 1.9, `Service::FitContents` and `Service::PrintSheet`). The
grid measures with the probes of its own AutoFit command, and the print preview serves the
job without its settings, which cannot change while the macro waits. The browser does not say
whether its print dialog was cancelled, so a job counts as printed once that dialog closes.
Sizes measured for another state of the workbook are refused. Not built: copies, page ranges
and printing a whole workbook or a range, which keep their typed refusals.

`hello:vba-dialogs` and `hello:vba-autofit` disappeared with the old server.
Extend `calc-host/automation/print.rs`, `calc-skin-host/macros.rs`, `dna-grid/{printing,autofit}.rs`
and the shell's service handling. Send a stamped print job for PrintOut/PrintPreview or
bounded text, font and scale for Range.AutoFit. Use the real worksheet print plan and
page font metrics. Reject stale measurements and unsupported printing explicitly.

**Exit.** A served macro changes a column width from a measured string, previews the
expected sheets, cancels or completes printing and resumes once. Compare desktop and
browser capability branches with the same job.

### U3.09 Restore runtime add-in management

**dc-flud4** · Needs U0.02, U3.01, U2.04

`dnacalc/application_addins.rs`, `calc-addin-host/host.rs` and desktop `app.rs` still
support startup providers. The old panel is gone. Add `AddinSummary { id, kind, label,
state, origin, features, error }` and admitted list/load/unload operations to the host
contract. Expose the manager through kit dialogs and Options. Honor trust and capability
before loading XLL, XLAM, COM or Office providers. Merge functions, ribbon contributions,
RTD and async completions into the existing runtime. Revoke actions, panes and callbacks
on unload. Resolve the active workbook at invocation.

**Exit.** Load and unload an XLAM and supported XLL from the page, calculate through
their functions and check invalidation, cancellation and RTD cleanup. Denial or duplicate
load creates no second provider. Browser-native XLL and COM attempts refuse explicitly.

### U3.10 Bind workbook, XLAM and XLL ribbons to the shared tree

**dc-hg2ms** · Needs U0.02, U2.01, U3.09, U2.05, dc-y42xo

Use `calc-doc/ribbon.rs`, `calc-host-vba/ribbon.rs` (`AddinRibbon`, `RibbonInput`),
`calc-addin-host/host.rs` and the browser provider work dc-y42xo. Translate initialized
snapshots to U0.02 contributions. Resolve `idMso`, `idQ`, before/after anchors, visibility,
`startFromScratch`, contextual sets, QAT, File and context targets in U2's tree. Keep
onLoad, getLabel, getEnabled, getVisible, getPressed, onAction and invalidation in the
provider. Map control ID and revision to an opaque token. Recheck availability on dispatch.
A workbook switch or unload invalidates stale actions even if a menu is open.

**Exit.** An authored workbook and XLAM on desktop, worker and serve show their tab,
run the callback once, change its label/state and remove it on close. A supported native
XLL contributes and invokes its UI on Windows. Observe QAT/File placements and one stale
click refusal. No callbacks run while policy blocks the provider.

*Built 2026-12-25 for native, Excel-DNA, xlOil and Office add-ins on Linux, and for XLLs and Office add-ins in the page:*
`calc-skin-host/src/addin_ribbon.rs` turns each add-in's XML into one `Contribution`, `dna-kit/src/addin_ribbon.rs` puts it
among the ribbon's tabs with key tips and search, and a press waits on the `AddinDesk`. An XLL gives its XML
through `xlDnaRibbon`. Open: ribbons of workbooks and XLAMs, QAT and File, contextual tabs, `startFromScratch`, serve.

### U3.11 Replace the COM ribbon script

**dc-1vizt** · Needs U3.10

`calc-com-host/{ribbon,office/ribbon}.rs` already parse `IRibbonExtensibility` buttons
and expose tokens and revisions. Desktop `app.rs::update_ribbon` posts `ribbon:` strings.
`src/ribbon.js` waits for deleted `#dc-workspace`. Publish the COM projection through
the same contributions and route clicks back on the owning STA. Preserve tab/group
identity, invalidation, disabled states and errors. Remove `ribbon.js`, its injection,
the string listener, sender and bridge exception in `web/desktop-bridge.js`.

**Exit.** A Windows COM add-in appears in the real Classic ribbon, runs once, invalidates
and unloads. Late tokens refuse. The page has no injected toolbar or ribbon transport.

### U3.12 Project CommandBars into shared menus

**dc-1r82v** · Needs U0.17, U3.09, dc-sr88m

Use `calc-object-model/command_bars.rs`, dc-sr88m's desktop binding and
`calc-host-vba` callbacks. Project caption, mnemonic, tag, order, BeginGroup, visible,
enabled, checked, submenus and token into `CommandNode`. Merge by target and provider
in grid cell and object menus, `dna-shell/workbook/sheet_tab_menu.rs` and Retro's menu
bar. Keep the context target pinned and observe cancellation of BeforeRightClick.
Rebuild on mutation and remove temporary controls on unload.

**Exit.** A VBA add-in adds, disables, changes and deletes a nested cell and sheet-tab
item. Click and mnemonic target the right cell or tab once. A cancelled menu and an
unloaded provider cannot invoke it. Check a legacy menu on Retro.

### U3.13 Host Office.js panes in the shell dock

**dc-o4g6m** · Needs U0.02, U0.15e, dc-17spk.5

`dnacalc/{office_page,office_connection,serve}.rs` and the socket-only
`__dnacalcOfficeConnect` path exist. Use dc-17spk.5's scoped `calc-office-js` batches
and events. Move pane chrome into a kit dock slot. Pass an approved isolated content
handle over the pane surface. Connect WebView2, served and web frames to the owning
workbook using the same admission, origin and lifetime checks. Keep add-in scripts
inside their isolated context. Retire the serve-only page injection for pane chrome.

**Exit.** Open, resize, focus and close an Office pane on the desktop and both browser
routes. A batch reads and edits the current book and one selection event arrives.
A different origin, closed frame or replaced book cannot reuse the channel.

*Built 2026-12-23, for the web page:* `calc-skin-host/src/office_panes.rs` opens a pane as a surface and
answers its batches. The page asks for its files (`WorkbookRequest::PaneContent`, 1.56), and
`dna-kit/src/office_panes.rs` runs them in `office-frame.html`, a sandboxed frame. Both sides post JSON text
over the surface (`SurfaceInput::Posted`, `SurfaceMessage::Posted`). Buttons are on the ribbon (U3.10) and in the Add-ins window. Not
built: the add-in's dialogs, and moving `dnacalc serve` and the desktop from their
own path (`office_page.rs`, `host.js`) to this one.

### U3.14 Attach COM custom task panes

**dc-bcr8l** · Needs U3.13

Extend `calc-com-host/office.rs`, desktop `app.rs` and the platform window adapter.
Bind a native content handle to the same pane ID, provider, owning window, visibility,
dock side and bounds as U3.13. The shell owns the slot and sends focus, DPI, visibility
and resize changes. The desktop places the provider's child surface within the slot
and destroys it on the STA. Keep native handles out of the page.

**Exit.** A Windows test provider shows, resizes, hides, reopens and unloads a task pane
in the correct window without covering a trust prompt. Closing the workbook releases
the content once. Unsupported hosts return a capability refusal.

### U3.15 Enforce transport-only carrier scripts

**dc-ttd74** · Needs U3.05, U3.11, U3.13, U0.29

Extend `tools/xtask/src/arch.rs` and `tools/xtask/architecture.json`. Desktop `app.rs`
also injects a no-print flag and `journal.rs::startup_script`. Deliver those values as
typed bootstrap data before recovery and printing. Allow only the shared transport bridge
as desktop injection. Check serve's HTML rewriting for `userform.js` and `office-host.js`
UI injection too. Allow ordinary bundled page and isolated provider assets. Inspect the
bridge for host-specific UI creation as well as checking injection call sites.

**Exit.** Deliberate inline UI, a second desktop script and a served DOM renderer fail
the check. Normal boot, journal close/recovery, print suppression in the harness,
Office panes and COM buttons work with only transport glue.

### U3.16 Restore Classic add-in acceptance

**dc-mfpvn** · Needs U3.09, U3.10

Extend `tools/xtask-harness/src/{app,app_xll}.rs`. The remaining OneCalc driver shares
the plan format and Excel answer records. Restore `xll-accept classic-preview` on the
installed Windows application. Drive the real add-ins dialog, enable-macros card, Name
Box, formula bar and result probes. Keep file save/reopen and unload checks, one verdict
path and calculated provenance. Never score a cached value.

**Exit.** Run the existing XLL and XLAM sets through Classic. Report matched Excel over
all cases per set and overall. Mismatched, refused, failed and missing all count as
failures. A deliberately missing answer lowers the reported rate.

**U3 exit.** Real macros take answers, including range pointing, and forms deliver input
on all capable carriers. Show a running and debugged macro, a workbook/XLAM callback,
native XLL and COM controls, CommandBars, panes, status and clean teardown. Carrier-only
fixtures from U0 cannot establish this.

## U4 · Complete a real task in each other view

Use the existing smoke workbooks and extend the small owner example where useful.
Start with A1 = 1, A2 = 2 and A3 containing `=A1+A2`. Add A4 containing `=A3*2`
for the dependent and a named, validated input for Map and Forms. Reset the fixture
between journeys. Keep each task independent of ribbon completion.

### U4.01 Follow a calculation in Inspector

**dc-t8a64** · Needs U0.24

`dna-view-inspector/{lib,audit,dependency_tree,trace}.rs` already display instruments.
Connect the same selection to `query::Deps` in both directions and `ContributionsAt`.
Keep observed execution separate from derived dependencies, show coverage, and reuse
`grid.select-direct-precedents` and `grid.select-direct-dependents` in `dna-grid/lib.rs`
for Ctrl+[ and Ctrl+]. Extend the existing inspector-dependencies and contributions cases.

**Exit.** Select A3. See A1 and A2, A4 as reader and a trace where available. Follow both
shortcuts against Excel and return. Change an input and verify the dock and bench update
without a second selection or stale trace.

### U4.02 Draft a Notebook from single formulas and selected cells

**dc-n5u9c** · Needs U0.24

`dna-view-notebook/lib.rs::structure` reads tables and `FormulaRun.members`, capped at
100 items. `calc-skin-host/structure.rs` also returns `Structure.standalone`. That is
where a lone A3 goes. `commands.rs::link` currently links one range or spill.
Use the same bounded chain builder for `notebook.draft` and `notebook.link`. Merge
standalone, runs and exceptions without duplication. Follow direct precedents with
`Deps`, order inputs before readers where possible and label cycles and partial coverage.
Do not claim the capped sample is complete. Render with `stage.rs` and prevent empty Keep.

**Exit.** On the original three-cell book, both entry routes show A3 and its A1/A2 inputs.
Drafting changes no cell. Keep binds existing cells once. Edit A3, run with Ctrl+Enter,
check Classic, undo and reopen. Retain Sales, spill and multi-cell range coverage.

### U4.03 Reveal a small model and its wires on first use

**dc-v2ef8** · Needs U0.24

`dna-view-map/board.rs` already has `Scope::Book`, sheet drill-down, `NamedPort`,
standalone nodes and `local_wires` for a selected reader. The book overview can still
show just a formula count. For a small model, expose the useful sheet detail and
connections without guessing which box to drill. Reuse `StructureOf`, `DependencyAtlasOf`
and budgeted `Deps`. Keep `Node` and `Wire` identities stable, label omitted nodes and
retain `Fit::Simplified` for large books. Use `commands.rs` and `detail.rs` for reveal.

**Exit.** Open the named-input example. Read input, A3, A4 and correctly directed edges.
Click A3 and see it selected in Classic when allowed. With Classic excluded keep the
selection in the permitted view. Existing map-stock and map-links cases still work.

### U4.04 Author in Forms maker and run in App

**dc-54zkh** · Needs U0.25, U0.15e

`dna-view-app/{lib,rail,controls,trial}.rs` already have two `Surface` instances,
`InputCandidates`, `OutputCandidates`, a grid picker and `PageRenderer`. Make the empty
state lead to `forms.create` when permitted. Pick from the rail with `forms.add-cell`,
keep `Bound` anchors through presentation changes and run via `view.app`. Distinguish
live `app.commit-input` and batched `app.apply-inputs`. Honor validation, protection,
save review and U0's preferred-view offer. Never expose authoring handles in App.

**Exit.** Choose a validated input and calculated output, publish, edit and observe the
result. Invalid input refuses. Apply two drafts once, undo and reopen. Verify empty,
App-only and locked cases, preserving the existing app-input-editors and close cases.

### U4.05 Expose Explore formula from a cell

**dc-h33jn** · Needs U0.24

`dna-view-explorer/workbook.rs` already pins `TrialFor { at }` on `explorer.dock` and
`explorer.apply` sends a reviewed `Batch` with caller workbook, base and expects.
`bench.rs` already offers Apply to cell. Expose the cell action from the allowed tool
menu and search and reuse the `classic-explorer` cases. Keep the `FormulaContext`
snapshot and apply callback boundary. Standalone Explorer gains no workbook dependencies.

**Exit.** Explore A3 with its inputs, change the trial and move the selection. Apply only
after review to the original caller. Reject a stale second apply and close on book
replacement. Undo from Classic and verify the standalone tool still has no cell action.

**U4 exit.** All five journeys work through the same page and the applicable tool menu.
The wider cases of the November milestones that are left are in dc-1vsn6.8 (Windows) and
dc-1vsn6.10 (what the views refuse).

## Remaining migration evidence

### M.01 Repair the old smoke harness and confirm reported failures

**dc-8vk22**

The dc-8vk22 failures were reported at `b05cca0d7`. Reproduce the calc-addin-host quiet
period, calc-host integration and dna-shell reactive-owner failures on a free machine.
Preserve assertions and reconcile dc-46bv7. `tools/xtask-harness/src/app.rs` still has
`WorkerCalculation` and `WorkerPathPersona` with obsolete `app_fixtures` worker messages.
Port used cases to skin packets, retire unused actions and stale renderer paths and run
`app_paint.rs` against Classic. This owns item 7 of dc-1vsn6.1.

**Exit.** Record each original failure's resolution with its actual target result, including
load sensitivity. No harness action sends old Started/Calculation/TileAdmission messages.
Record a Classic paint comparison and any differences.

### M.02 Verify the installed runtime migration

**dc-omcmb** · Needs U0.05, U3.06, U3.10

The server moves and crate removals have landed. Keep dc-omcmb in progress for Windows
evidence. Use `dna-calc-desktop/{app,carrier,vba_debug}.rs` and `dnacalc/serve.rs`.
U0.05 owns the last intent deletion. Preserve the command-line add-in and debugger routes.

**Exit.** Install and exercise open, edit, save, reopen, a macro break with DNA Kode
attach through `--debug-vba`, startup add-ins and their ribbon. Verify serve uses only
the current runtime. Record the installer and absence of the retired crates and intent.

### M.03 Account for the seven retired server paths

**dc-1vsn6.1** · Needs U3.03, U3.04, U3.05, U3.07, U3.08, U3.11, U3.12, U3.13, U3.16, M.01

Keep dc-1vsn6.1 as the cross-carrier comparison of old and current behaviour. Use the
same workbook in desktop and serve. Map item 1 to U3.09–12 and U3.16, item 2 to U3.01,
item 3 to U3.02–05 and U3.08, items 4 and 5 to U3.06–07, item 6 to U3.13 and item 7 to
M.01. Compare the visible workbook and provider identity across these actions.

**Exit.** Record a concrete result for each former path with a link to its new smoke
case or documented retirement. No accepted path depends on the deleted server.

### M.04 Reconcile the original page removal

**dc-uhq1j** · Needs M.02, M.03

Keep dc-uhq1j for the final inventory. Compare the pre-`b05cca0d7` page's commands and
smoke coverage with `apps/dna-calc-preview/tests/smoke/cases.rs`, the installed package
and current architecture rules. Record remaining gaps against dc-1vsn6.11,
dc-1vsn6.8 and dc-1vsn6.9. Retain the historical commits and evidence in the tracker.

**Exit.** Installer ships only the new page, the old crates and `SkinIntent` are absent,
AGENTS targets the current page and each uncovered behaviour has an owner. A historical
case count alone cannot close the migration.
