# DNA Calc UI review

Reviewed 2026-10-30 for **dc-971p — DNA Calc UI: Excel-parity grid and skin polish**.
Review/tools task: dc-971p.1. Implementation tasks: dc-971p.2–dc-971p.15.
The grid inventory below reflects the 22 November update. The other sections retain the
original review and its validation record.

DNA Calc is already useful for opening a workbook, inspecting calculated cells, making basic
edits, and looking at dependencies. It is not yet a dependable replacement for Excel's grid.
The biggest obstacle is the editing contract: the cell editor and formula bar disagree about
commit and navigation, and ordinary range/navigation/clipboard operations are incomplete.
Build that contract before adding more controls. The other skins have useful inspection
functions, but their names sometimes promise more authoring than they currently offer.

## Evidence and limits

- Local source: master at `485c4b6831d9223870c18f591f11882c70bd2ef0`, after
  `git pull --no-rebase`. No product or harness source changed for this review.
- Published DNA Calc: [dnacalc.com](https://dnacalc.com), release
  `20261030T120637Z-a029649a9c2b`; OneCalc:
  [dnaonecalc.dnacalc.com](https://dnaonecalc.dnacalc.com), release
  `20261030T121556Z-a029649a9c2b`. Their `/build.json` files identify source
  `a029649a9c2b3fdebd5bae246e8df03bc5266105`. Direct browser loads and manifest fetches were
  used; a search engine's older landing-page snapshot is not evidence of the current site.
  `git diff a029649a9c2b..485c4b6 -- apps tools/xtask/src/app.rs` is empty. Calculation
  libraries have changed since publication, so published numerical results are not attributed
  to the newer local build.
- Read `AGENTS.md`, `WORK_SETS.md`, `BULK_PORT_PLAN.md`, the architecture plan (especially
  §§8.1–8.7 and 9), all six skin implementations, shell, skin registry, controller, worker
  transport, shared formula UI, OneCalc session/surface, Strand tokens and `STRAND.md`.
  There is no file named `STRAND_DESIGN_LANGUAGE.md` in this checkout; `STRAND.md` is its
  retained copy and explicitly makes the token crate authoritative.
- Browser inspection uses real rendered pages at **1440×1000, 1024×768 and 390×844 CSS pixels**,
  device scale 1. Chrome supplies screenshots and exploratory keyboard/pointer observations;
  the existing app smokes exercise Chrome and Firefox. The desktop-window smoke at 500 px does
  not establish the usability of a 390 px viewport or touch input.
- Reused fixtures: `calc-host/tests/fixtures/dc_gf0/cut-base.xlsx` (three sheets, names and
  dependencies), `dc_09v/formats.xlsx`, `dc_6yw/conditional-formats.xlsx`,
  `dc_6yw/data-validation.xlsx`, and `calc-doc/tests/fixtures/dc_5sr/features.xlsx`.
  These paths are under `crates/`. The last file actually contains frozen panes, H1:I1 merged,
  styled cells, wrapped text, a comment on A1 and a hyperlink at K1. Its package XML was read
  alongside the rendered page; preservation in a package is not credited as UI support.
  Small interactive examples were typed into a new workbook, not installed as new fixtures.
- Excel is not installed here. This is a browser/source review, not a new live Excel parity
  capture, native desktop review, screen-reader certification or numerical agreement claim.
  The keyboard reference is Microsoft's [Excel keyboard documentation](https://support.microsoft.com/en-us/accessibility/excel/keyboard-shortcuts-in-excel),
  used for behaviour, not visual assets. Future edge cases need pinned Windows Excel observations
  where documented behaviour is insufficient.

## Browser tools and reproduction

Everything installed for Step 0 is under `/home/koderbot`; no sudo, system package installation,
Trust Center change or repository code fix was needed.

| Tool | Installed version / location |
|---|---|
| Chrome for Testing | 156.0.8078.80, `~/.local/share/dnacalc-browsers/chrome/linux-156.0.8078.80/chrome-linux64/chrome` |
| ChromeDriver | 156.0.8078.80, sibling `chromedriver/linux-156.0.8078.80/chromedriver-linux64/chromedriver` |
| Firefox | 159.0, sibling `firefox/linux-stable_159.0/firefox/firefox` |
| GeckoDriver | 0.37.1, `~/.local/share/dnacalc-browsers/geckodriver` |
| Screenshot runner | Puppeteer Core under `~/codex-runs/ui-tools`; `~/codex-runs/ui-review.mjs` |

The three Puppeteer browser downloads used `npx --yes @puppeteer/browsers install
chrome@stable`, `chromedriver@stable` and `firefox@stable`, each with
`--path ~/.local/share/dnacalc-browsers`. GeckoDriver came from Mozilla's release archive.
Firefox needed GTK/Pango/Wayland/X libraries absent on this host. Ubuntu `.deb` packages were
downloaded with `apt-get download` and unpacked with `dpkg-deb -x` into the browser directory's
`sysroot/`. Firefox 159 also requires a newer NSS than the host's 3.114; Debian's
`libnss3_3.132-1_amd64.deb` was unpacked there. These files only affect processes using the
environment below. Archives and the GeckoDriver release metadata remain in the home directory.

`tools/xtask-harness/src/accept.rs` (browser table) finds drivers through `CHROMEDRIVER` and `GECKODRIVER`, then PATH.
ChromeDriver finds `google-chrome` on PATH. `~/.local/bin/google-chrome` and `firefox` are links
to the downloaded browsers. `~/.local/bin/chromedriver` links to the matching driver.
`~/.local/bin/geckodriver` is a small shell wrapper that sets the local library path and invokes
the real driver with `--binary` pointing to the downloaded Firefox. Thus the existing harness
needs no new browser-binary option.

```bash
cd ~/projects/DnaCalc/DnaCalc
source ~/codex-runs/ui-browser-env.sh
# Sets PATH, CHROMEDRIVER, GECKODRIVER and LD_LIBRARY_PATH to the home installs.
cargo xtask app smoke calc       # routine core, all six skins
cargo xtask app smoke onecalc    # routine formula/session core
# Reuse an existing bundle during a UI iteration; a filter searches all cases.
cargo xtask app smoke calc --bundle target/dnacalc-bundle --group alignment
cargo xtask app smoke onecalc --bundle target/onecalc-bundle --case "replace its code"
cargo xtask app smoke calc --suite full
cargo xtask app smoke onecalc --suite full
cargo xtask app smoke calc --suite full --list
```

The core has 32 cases across both apps. `--group` and `--case` can repeat; groups match their
exact names, and case names match a substring without regard to case. Each group starts a fresh
page with cleared storage/downloads and a restored viewport. A filtered later case runs its
earlier group prerequisites with every assertion intact; failures there fail the run too.
Output reports selected cases, prerequisite counts and wall time per group, including page
setup. Browser totals exclude bundle builds. A filter selecting no case fails with exit 2.
`--list` requires neither browser nor bundle. Full suites also run in `cargo xtask sweep`
(the `app-smoke` step); site smoke retains every ordinary case. Worker-fault/latency cases
need a local bundle and run in sweep, not against the site URL.

Run cargo commands sequentially. Bundles are `target/dnacalc-bundle` and
`target/onecalc-bundle`. For repeat screenshots, serve them in separate terminals:

```bash
python3 -m http.server 8743 --bind 127.0.0.1 --directory target/dnacalc-bundle
python3 -m http.server 8742 --bind 127.0.0.1 --directory target/onecalc-bundle
```

```bash
node ~/codex-runs/ui-review.mjs local
node ~/codex-runs/ui-review.mjs published
```

The runner loads actual apps, uploads the existing fixtures through their file input, types
examples, switches skins, resizes the viewport and captures screenshots. Its JSON observations
and logs live in `~/codex-runs/`. It is review tooling outside the repository, not a second app
test harness. Future regression checks belong in the existing `cargo xtask app smoke` cases.

## Screenshot catalogue

All screenshots are in **`~/codex-runs/ui-shots/`**, intentionally outside git. Names use
`{local|published}-{scene}-{width}x{height}.png`. Each scene below has all three sizes.
They show the initial review builds.

| Scene | What to inspect |
|---|---|
| `calc-empty` | Blank grid, large always-visible iteration controls, no useful first action beyond New/Open. |
| `calc-grid` | `cut-base.xlsx`, Data!B1 selected, formula `=A1*10`, value 10; amber selection and restrained grid. Footer and sheet tabs are cramped at desktop height. |
| `calc-canvas` | The same B1: A1 on the left, five readers on the right, inspector beside it. Literal input/value duplicated; long addresses split in the inspector. |
| `calc-atlas` | 22 formula cells calculated in this fixture; sheet census and diagnostics. At 390 px the wide table needs lateral access to its state columns. |
| `calc-ledger` | 22 formula rows with formula/value/state/read-count columns. At 390 px the first columns dominate; controls wrap without a clear reading order. |
| `calc-tree` | Defined names and sheet/row/cell outline; B1 selected. Useful source/value comparison, but repeated addresses and row scaffolding consume space. |
| `calc-notebook` | Data's 13 authored cells rendered as blocks. Each literal repeats its input, value and provenance sentence; only part of the sheet fits on screen. |
| `calc-features` | Imported styles/merge/comment/panes fixture. Number format and CF display work, but bold/wrap/merge/comment/link affordances are absent. |
| `calc-formats` | Thousands separators, percentages, dates, negative sections and custom text; stored row/column sizing and hiding. |
| `calc-conditional` | Imported rule colors, bars, original icons and selected number format; this is display, not a rule editor. |
| `calc-validation` | A1's list and input prompt; options are mouse targets rather than a complete keyboard list interaction. |
| `calc-spill-blocked` | `=SEQUENCE(3,2)` at C1 blocked by 99 at D2: `#SPILL!`, without an explanation pointing to D2. |
| `calc-refused` | `WEBSERVICE` refusal, distinct from a calculated worksheet error. Exact reason is in the selected cell's footer. |
| `calc-stale` | Manual mode, A1 changed to 9 while B1 still displays 10 with stale styling/text; the earlier action status can still say “Recalculated”. |
| `calc-dark`, `calc-high-contrast` | Existing token themes applied to the mixed-state grid; theme switching does not solve layout or semantics. |
| `onecalc-empty`, `onecalc-sum` | Formula workbench; A1=1.5, A2=2, blank A3 gives SUM=3.5. Result is printed twice. At 390 px the catalogue comes before scratch inputs. |
| `onecalc-array`, `onecalc-error`, `onecalc-refused` | 3×2 array, `#DIV/0!` with meaning, and unknown-function diagnostic with no value, respectively. |

## What a person could do on 2026-10-30

All Calc skins share New/Open/Save, workbook Undo/Redo, Automatic/Manual, Calculate, iteration
controls, sheet tabs, name box, formula bar and themes. File bytes stay in the browser.
The shell and controller keep one workbook across skin changes. Save generates a download;
it does not prove the file reached durable storage. New/Open need an unsaved-work decision.
Changing skin cancels the shell draft; skin-local state is rebuilt when the view remounts.

| Surface | Useful capability today | Limit and proposed cut |
|---|---|---|
| **Grid** | Select a cell/rectangle/axis; arrows and basic Home/Tab/Enter; type/F2/double-click edit; Delete; internal copy/cut/paste; Ctrl+D/R; whole-axis insertion/deletion; scroll; zoom buttons; imported number formats, sizes, hidden axes, CF, DV prompts/list and some charts. Formula bar has highlighting, completion and signature help. | Editing is inconsistent, system clipboard absent, formatting/layout tools incomplete. Keep active address, source and result state; put iteration limits and technical timings behind Calculation/Details. Name “Insert” should say what will be inserted. |
| **Canvas** | Inspect the active cell's real dependency neighbourhood; click a chip to select it; extend backward/forward depth using buttons or `[`/`]`; Esc resets depth; F9 calculates. Inspector gives source, value, provenance, format and reads/readers. | This is a dependency inspector, not the durable movable-card canvas in architecture §8.6. Depth is capped at six, twelve chips per column, and ranges are terminal summaries. Chips are click-only divs. Remove duplicate literal input/value and repeated inspector prose; add explicit omissions, keyboard source navigation and pan/zoom/reset before authoring gestures. |
| **Atlas** | Read workbook/sheet census, actual result provenance counts, calculation mode, refusal groups, last timings and wasm memory. No skin-specific edit command. | Useful diagnostic truth, weak navigation: sheet rows and refusal groups do not take you to a fix; only the first 30 reasons are listed. Lead with “what needs attention”, then clickable sheets. Hide revision/intent/memory details. “100% calculated” is not “100% matched Excel”. |
| **Ledger** | Audit formula cells across workbook or current sheet; filter errors, provenance, text or readers of active cell; sort by address/value; group by provenance; page 100 rows; click a row to select its source. | The formula table excludes literal inputs by design. No keyboard row navigation or inline reason/recovery. All read/reader/format columns compete with the primary formula/value/state. Hide these optional columns; keep filters, counts and a reason drawer; preserve filter/page on return. |
| **Tree** | Fold workbook/names/sheets/rows; Up/Down move focus, Left/Right fold, Enter selects a cell; inspect source/value/provenance; focused cell gets dependent count. Formula bar edits the selected cell. | It organizes physical worksheet rows, not user-defined block hierarchy. Initially 50 rows/sheet, at most 30 cells/row; dynamic spill children are omitted. Keep a useful outline but do not imply hierarchy changes Excel scope. Collapse row scaffolding, offer search and labelled columns, preserve folds; reserve dependent counts for inspection. |
| **Notebook** | Read sheet cells in row order, forty blocks/page; edit an existing input and Enter to commit through the same host; see result/refusal/provenance. Spilled values can appear without editable source. | No blank-sheet creation flow, prose/markdown, explicit block order, insertion, linking, run policy or durable layout editor. Inputs are plain unlabelled fields, with no shared assist or Esc handler. Stop repeating every literal three ways. A selected block must update active source; add cell-backed creation and trustworthy editing before richer prose. |
| **OneCalc** | Evaluate one formula against a 12×8 scratch grid and typed inputs on named fixture sheets; choose dynamic/legacy form and formula address; inspect scalar/error/array, exact decimal where supplied, diagnostics and reference reads; search catalogue and insert functions; shared assist/help and themes. | Scratch cells are typed inputs, not a sheet of dependent formulas. En-US/1900 settings are fixed; there is no fixture save/restore/share, trace workbench, format/locale UI or UDF UI. Cut library names from the opening sentence, duplicate result text and default expanded read logs. Put editable inputs ahead of the function catalogue on phones. |

Architectural boundary: shared editing/highlighting/help/value/diagnostic presentation belongs
in `apps/dna-formula-ui`, with narrow host-supplied traits such as `SheetNames`. OneCalc and
that library must remain free of calc-engine, calc-doc/model and calc-host. Workbook selection,
spills, subscriptions, worker messages and skins stay in `apps/dna-calc`. Do not make OneCalc
a small workbook engine or copy its controller into Calc.

## Grid parity inventory, updated 2026-12-15

Done covers the behaviour named in the evidence column. Partial includes the limits in the
follow-up column. The group names refer to the existing browser smoke, which drives the
Classic grid, formula field and worker. The original [grid cases](https://github.com/DnaCalc/DnaCalc/blob/92c15aa7b44f/apps/dna-calc/tests/smoke/cases.rs)
and the [Classic preview cases](../../apps/dna-calc-preview/tests/smoke/cases.rs) use different groups.
The December updates below cover the Classic preview shared with the desktop.

Lanes ux1–ux4 added or reran the Classic cases in dc-971p.67–.70. The combined ux5
targeted smoke passed 32/32 cases in each of Chromium and Firefox, covering formula entry
and formula-bar parts, horizontal paging, Go To Special, fill, wheel zoom, spills and imported
merge edits. The workbook VBA completion regression went from 0/1 to 1/1 in each browser.
With the last example reply delayed, the Flash Fill regression went from 0/1 to 1/1 in each.
Firefox core passed 457/457 before and after the Flash Fill smoke fix. The browser logs are
under `~/codex-runs/ux5/` on dna-koderbot. Windows Excel measurements stay with the
beads in the follow-up column.

ux6 added the worksheet tab menu, mouse reorder and status aggregate toggles in dc-971p.74.
The six focused cases went from 1/6 to 6/6 in both Chromium and Firefox. The caret case
passed in both builds. Browser logs and the Windows handoff are in `~/codex-runs/ux6/`.

The wck1 Windows spot check on Classic 0.1.0.14787 matched Excel on the B2:C3
Enter and Tab sequence, replacing A1 and recalculating B1, and workbook Undo and Redo.
The comparison covers those cases only.

| Excel grid surface | State | Current evidence | Follow-up |
|---|---|---|---|
| Single-cell selection | Done | `basics` checks click and name-box selection, authored text in the formula bar and the active cell announcement. | — |
| Ranges and whole axes | Partial | `selection` checks Shift extension, row and column keyboard selection, Ctrl+A region then sheet, Ctrl-click areas, named rectangles and drag with autoscroll. `classic-current-region` checks both Ctrl+A and [Ctrl+Shift+Space](https://support.microsoft.com/en-us/accessibility/excel/keyboard-shortcuts-in-excel) from a cell through the region to the worksheet. `classic-disjoint-space` expands separate worksheet ranges with Shift+Space and Ctrl+Space, joining shared bands while retaining the active cell. | Interior-anchor extension and multiple selections inside tables need Excel comparison (dc-971p.74). |
| Basic navigation | Done | `selection`, `edges` and `classic-horizontal-navigation` exercise arrows, Tab/Enter and their reverse directions, Home/Ctrl+Home, Ctrl+arrows, Ctrl+End, PageUp/PageDown and Alt+PageUp/PageDown. | — |
| Navigation edges | Partial | `edges` checks hidden-row and hidden-column skipping, clamping and editing at XFD1048576, including at maximum zoom. The name box becomes editable when the first active cell arrives. `classic-navigation-physical-edges` and `classic-formula-bar-physical-entry` check the displayed selection and typed address before Enter. `selection` checks blank gaps and a formula displaying empty text. `classic-current-table`, `classic-column-space` and `classic-table-row-space` check successive table selections with Ctrl+A, Ctrl+Space and Shift+Space. | Excel's retained used-range edges remain open (dc-971p). |
| Enter/Tab within selected ranges | Done | `selection` checks vertical and horizontal walks, wrap and reverse. Ctrl+Enter relocates formulas and groups the rectangle into one Undo/Redo step. | — |
| Type-to-replace cell entry | Done | `basics` and `edit-state` type values and formulas through grid focus, verify recalculation and check the next selection after commit. On the latency page, `classic-type-ahead` holds the Enter reply while Up and formatting shortcuts arrive. It checks Ctrl+1, Bold, consecutive Italic, Underline, Strikethrough and Percentage, and Undo of the last format. | — |
| F2, double-click and Esc | Partial | `edit-state` opens authored source with both gestures, preserves exact source on Escape, and exercises completion and synthetic composition. | Native IME and double-click caret placement within proportional text still need comparison (dc-971p.62). |
| Formula bar editing | Done | `edit-state` and `classic-formula-entry` cover Enter/Tab and reverse movement, completion, shared history, rejected drafts and focus. `formula-bar-parts` covers F9, trace and completion after workbook VBA is enabled. `classic-formula-syntax` checks that the formula bar underlines an incomplete formula, clears the underline when corrected and commits the result. | — |
| Pointing to references | Done | `edit-state` and `classic-formula-entry` cover clicking, dragging and arrow pointing, F4 on both range ends, cross-sheet references and preserving the original edit target. `classic-formula-caret` checks that Home, End and Ctrl+Left return to caret movement in the draft. | — |
| Fill | Partial | `clipboard` and `fill-handle-copy` cover Ctrl+D/R, drag-copy, numeric/date series, relative references, preview cancellation and one-step Undo. `fill-text` covers numbered text and the supported Flash Fill patterns. `classic-fill-handle` double-clicks to fill the blank part of a data region and checks relative formulas and Undo. | Edit Custom Lists (File, Options) keeps the user's own lists with their other personal settings, and `classic-custom-lists` adds one, reloads and fills from it. Series with AutoFill does not use them yet, and Sort does not offer them. Broader Flash Fill patterns remain with dc-971p. |
| Internal copy/cut/paste | Done | `ranges`, `clipboard` and `clipboard-history` exercise immutable snapshots, reference relocation, source moves, copy outline, cancellation and Paste Special values/formulas/formats. | — |
| System copy/paste | Partial | `clipboard` ingests real external TSV and HTML, exports a table to a separate text field, supports text fallback and verifies atomic malformed-input refusal. `classic-clipboard-html` checks Ctrl+V from an external HTML table, including an in-cell line break, a formula, a blank and one Undo. It checks bold and colored text, an italic formula and a fill on the blank, including the text and fill colors in print preview. `classic-clipboard-merged` pastes a merged HTML cell and takes it back with one Undo. `classic-paste-office` pastes a table in the shape Office writes: a merged title with border and font size, a custom number format, a Text cell that keeps its zeros, wrapped text and a formula, in one edit. The shell checks number formats, borders, font, wrap, vertical alignment and merges through Undo and Redo. The shell tests hold a menu Paste reply through Down, a target change, a view switch and Open. Down runs after Paste. A different target rejects the reply and a different view or workbook cancels it. `classic-copy-table` reads back tabbed text and an HTML table through a real browser paste. It changes the pasted input to check that the copied formula follows it. `classic-menu-paste-table` supplies Home > Paste with HTML and a conflicting text alternative. It checks the line break, formula, underline and strikethrough, nested-table refusal and Undo. The three cells use two class rules. The middle cell takes bold and italic from separate classes and its color from the inline declaration. The shell checks a styled date formula and a styled blank through Undo, Redo and XLSX reopen. `classic-packed-copy` checks the system text and live formula from B2, D2, B4 and D4. The shell checks a refused diagonal selection, a second Copy still waiting for the browser, identical text from another page and a consumed Cut. | Cells accept inline declarations and simple `td` and `.class` rules from preceding style blocks. Other selectors and formats on part of a cell's text are ignored; nested tables refuse. Pasting from Windows Excel's own clipboard is in the [Windows queue](windows-queue.md) (dc-971p.62). |
| Workbook and text undo | Done | `edit-state` checks local text history and toolbar Redo during editing. `selection` and `clipboard` check workbook Undo/Redo with grouped edits and restored sources. | — |
| Row/column insert/delete | Done | `ranges` and `shift-sheets` exercise whole-axis edits and explicit shift-cell choices, cancellation, reference rewrites, Undo and XLSX reopening. | — |
| Resize / auto-fit | Partial | `axes` and `styled-fit` exercise typed dimensions, grouped header drags, Escape, double-click AutoFit and fitting from displayed font and text metrics. `classic-disjoint-space` checks resizing separate rows and fitting separate columns with one Undo each. A merge between selected columns no longer blocks AutoFit. The host checks both axes against one sample budget, excluding gaps. `classic-menu-fit-digits` fits four and eight digits in separate columns, keeps the gap and undoes both widths. The Normal digit calibration covers one to eleven digits at a seven-pixel pitch. `classic-fit-bands` opens the Windows bands.xlsx, fits B to 113 px and E to 63 px, and checks both gap columns and Undo. | The label estimate covers short, plain English text at a seven-pixel digit pitch. Recheck proportional text widths and other fonts on Windows. Merges touching selected cells and additional fitting combinations remain with dc-971p.16. |
| Hide / unhide | Done | `axes` checks Hide, Show, retained dimensions and history for both axes, plus XLSX reopening. `edges` checks navigation past hidden axes. `classic-hide-unhide-rows` and `classic-unhide-columns` drag the hidden band out from the next heading, undo the drag and use Show. | — |
| Freeze / split panes | Partial | `panes`, `split-panes` and `session-view` exercise imported and authored panes, independent scrolling, freeze/unfreeze, history and XLSX reopening. | Freezing from scrolled origins and editing through offset frozen bands need Excel measurements (dc-971p.62). |
| Sheet tabs | Partial | `shift-sheets`, `sheet-tab-rename` and `panes` exercise creation, rename, reorder, deletion, hide/unhide, Ctrl+Page navigation and retained selections. `classic-tab-commands` checks the tab context menu and `classic-tab-reorder` checks pointer reorder with Undo, Redo and XLSX reopening. `classic-grouped-tabs` checks Shift-click and Ctrl-click, the visible group count, formula entry on two sheets, an untouched third sheet and one Undo. The shell test also covers Delete and Ctrl+Enter across a range. `classic-grouped-format` checks Bold and one Undo across two sheets with different styles. Shell tests cover Format Cells fill and outline, date format and per-sheet widening, protection and recovery. `classic-grouped-borders` checks Thick Outside Borders and one Undo on both sheets. Shell tests cover inside lines, facing edges, diagonals, No Border and a merge on the inactive sheet. `classic-grouped-paste` checks Ctrl+V from an external HTML table, the formula and bold text on both sheets and one Undo. The shell checks tab-separated text, a styled blank, different sheet inputs, an untouched third sheet, protection and a changed tab group during a menu Paste. `classic-grouped-copy` checks that Ctrl+C and Ctrl+V relocate each worksheet’s own formula and undo both writes together. `classic-grouped-structure` merges and inserts a row on both sheets. The shell's `grouped_sheets` tests check inserted and deleted rows and columns, merge, fill, indent, Paste Special (values, transpose, formats, link), Format Painter and a cut on two sheets, each planned from that sheet's own cells, with Undo and Redo, and an untouched third sheet. Page Setup's OK gives every sheet all of the active sheet's settings, also without a change, as Excel does (`classic-page-setup-group`). AutoFit measures each sheet's own contents and lands as one edit (`classic-autofit-group`). Shell tests cover copying before grouping, different source styles, protection, a changed group, recovery and [refusal to paste a grouped Copy or Cut onto one sheet](https://support.microsoft.com/en-us/excel/select-worksheets). | Tables, filters, sorting, validation, conditional formats, and a print area, print titles or page breaks are refused on a group. Compare which of these Excel offers, and tab gestures and formatting, in WebView2 and Excel (dc-971p.62). |
| Number formats as displayed | Partial | `formats` checks percentages, dates, custom sections and imported formats. `format-cells` checks preview, authoring, history and XLSX round trips. General narrows to fit the available width. `classic-number-width` checks the 84 px scientific entry and width-3 masks. The workbook tests cover regional dates and automatic growth on Format Cells, including Undo. | Windows 0.1.0.14937 matched the scientific precision and date order. On 0.1.0.15039 built-in 22 retained 07:05 at 100% and 150% and showed 15 hashes at 75%. Excel read back all six widths and UseStandardWidth flags as expected (dc-edciq). Other pixel-level display and indicators remain with dc-971p.43. |
| Alignment as displayed | Partial | `alignment` checks stored horizontal and vertical alignment, indentation, wrap, justify and overflow. `format-cells` checks applied alignment and persistence. `classic-auto-row-on-open` reopens a wrapped cell, checks that the text fits and the next row follows, and checks for zero authored edits. | Compare row 10 of everyday and text baselines on Windows (dc-971p.43.1, dc-971p.43). |
| Fonts / fill / borders as displayed | Partial | `format-cells`, `layout` and `physical-styles` exercise ordinary font, fill and border rendering, including merged perimeters, patterns and gradients. | Excel pixel comparisons at extreme zoom remain with dc-971p.43. |
| Merged cells | Partial | `layout` checks a single render and semantic anchor and keyboard navigation past covered cells. `classic-merge` edits through a covered address and restores the anchor value with Undo. The native shell test `classic_merge_key_tips_merge_center_across_and_unmerge_with_a_warning` runs Home > Merge & Center (Alt H M C, A, M, U): the warning before values are discarded, Cancel, the Merge & Center toggle, Merge Across per row, Undo and XLSX reopen. The wck1 Windows comparison on 0.1.0.14787 matched Excel's upper-left warning, Cancel, Undo, Redo, Merge Across and sorting equal merged blocks. `classic-merge-outline` checks all four borders and a single centered value on page four when manual breaks split B2:D3 before row 3 and column C. | Compare toggle alignment, single-cell and multi-area Merge & Center, and the Format Cells merge warning (dc-971p.73). |
| Conditional formats as shown | Partial | Classic and its print preview draw a rule's fill, font color, bold, italic, underline, strikethrough, number format, borders, data bars and all 20 icon sets. `conditional_formats_dress_the_cells_as_excel_shows_them` compares 140 cells with Excel's `DisplayFormat`, and `classic-conditional-marks` reads the drawn cells. Bars and the 3 Arrows icons follow Excel's own print; the other sets are our drawings. The manager has applies-to, precedence and stop-if-true. Data bars have Excel's axis, negative color, border, solid fill and direction, and icons grow with the font: both were compared with Excel's pictures. New Formatting Rule makes color scales, data bars, 17 icon sets and Excel's formula, cell value, top or bottom, average (with standard deviations) and unique or duplicate rules, with fill, font color and style, underline, strikethrough, a thin outline and a number format. `a_new_rule_of_each_type_dresses_its_cells_and_survives_a_save` checks nine of them through XLSX, and `classic-conditional-new-look` makes one in the browser. A new rule goes above the others. Edit Rule changes any part of the format and leaves the rest (`classic-conditional-visual-rules`). | Imported extension rules are read-only, and rules that only the extension holds (3 Stars, 3 Triangles, 5 Boxes) are not read. A new data bar has no axis, as one a macro adds. Excel shows # when a number has no room beside its icon. |
| Data validation as shown | Done | `validation` covers keyboard list selection, prompts, Stop and explicit Warning/Information decisions. `validation-audit` and `candidate-validation` exercise invalid-cell circles, formula candidates and saved rule reopening. `dialog-validation`, `dialog-validation-list-entry`, `dialog-validation-entry-*` and `dialog-validation-custom-relative` exercise the Classic rule editor, limits, messages, list and formula entry, and Clear All. | — |
| Comments / notes / hyperlinks | Partial | `review-find`, `review-editing`, `review-create` and `classic-merge` cover marker and hover text, editing notes and threaded comments, hyperlink targets and XLSX reopening. `classic-hyperlink-editor` and `classic-hyperlink-external` create and reopen links with Ctrl+K. `classic-cell-review` creates a multiline note, edits it with Shift+F2, posts a comment and replies. It checks markers on blank cells, hover text and Undo. The host test reopens both in XLSX and excludes the compatibility copy of a thread. | Classic asks for an author. Oversized conversations show a marker only. Editing threads with mentions remains with dc-971p. |
| Spill ranges | Partial | `classic-spill` checks anchor and child outlines, the read-only child explanation and dismissal outside the range. `array-recovery` checks navigation to the owner. | Frozen-pane border clipping and Excel's muted anchor formula on child selection need Windows verification (dc-971p.62). |
| `#SPILL!` | Done | `classic-spill` and `array-recovery` outline the attempted range, name and select its blocker, then show recovery after it is cleared. | — |
| Find / Replace / Go To | Partial | `review-find` and `find-name` cover formulas and displayed values, scope, match options, literal Replace and names/ranges. `go-to-special` covers formulas, constants and blanks. `go-to-special-notes` selects cells with legacy notes. `go-to-special-visible` selects the portions of a range outside hidden rows and columns. `dialog-go-to-special-used-range` selects Current region and Last cell. `dialog-go-to-special-value-kinds` filters formulas and constants by value type. `dialog-go-to-special-differences` checks [row and column comparisons](https://support.microsoft.com/en-us/excel/find-and-select-cells-that-meet-specific-conditions-in-excel) on constants and blanks. `dialog-go-to-special-relative` compares relative formula patterns independently of their results. `classic-differences-import` opens diff.xlsx and checks case-insensitive text, a shared formula group with one different offset and a live spill. Workbook tests also cover single cells and disjoint areas. `classic-special-objects` uses the existing Object selection to select all six charts in ClassicCharts and checks Escape back to C3. `classic-special-object-range` checks Escape back to B2:D4 and `classic-special-object-empty` checks the “No objects found.” dialog with OK alone and no remaining status text. The shell checks hidden charts and rectangles, an oval alongside six charts, disjoint cells and refusal when some objects cannot be selected. `classic-special-object-shapes` selects all 20 shapes in shapes-paint4.xlsx in the Selection Pane, including freeforms and rotated rectangles. Escape restores B2:D4. `classic-special-object-controls` checks all 12 control faces and selection outlines, the linked checkbox stays checked and Ctrl+Shift+Space expands a single list box selection back to all 12. `classic-special-object-group` checks one outline at the group anchor. Shell tests include a hidden control without a caption shape and a group selected once without its children. `classic-find-long` checks Find Next from A1000, Replace at A1001, and Shift+F4 wrapping from A1002. `classic-find-pages` lists 1,002 matches, selects A1002 on the second page, returns to the first, reviews all changes and undoes them together. Workbook tests check column order across pages, inserted tabs, notes and refusal of a partial Replace All. The shell checks that a delayed reply leaves a changed selection alone. | Groups have selection frames only. Of the Forms controls, only linked logical checkboxes can be operated in Classic. Find All pages through 1,000 matches at a time. The cell and character budgets, unread objects, missing or duplicate object names, merged areas and differences without current sources remain with dc-971p.74. Excel and WebView2 selection edge cases are with dc-971p.62. |
| Zoom | Partial | `panes`, `ten-percent-zoom` and `wheel-zoom` cover direct entry, reset and Ctrl+wheel, scaled text and geometry, per-sheet retention and XLSX reopening. `classic-number-width` checks precision and hash counts through 100%, 150%, 75% and back to 100%. | Windows wheel notch increments and scroll anchoring remain with dc-971p.62. |
| Status aggregates | Partial | `review-find` checks six aggregates from current values, with separate stale, cached and refused counts and an explicit 10,000-cell limit. `classic-selection-summary` checks the default Average, Count and Sum and user toggles on the Selection bar. | Compare when Excel shows each aggregate for mixed, empty and single-cell selections (dc-971p.62). |
| Context menus | Partial | `review-find` covers right-click, Shift+F10, keyboard selection, Escape focus return and Shift+right-click for the browser. `classic-context-format-cells` applies a format to a range. `classic-cell-context` checks Link before Open Hyperlink and Link to this Range, disabled Paste commands before Copy, both commands after Copy, Insert, Delete, Pick, Link and keyboard access in a short window. `classic-menu-name-cut` checks that Cut enables Paste alone and that New Name on B2:C3 suggests Apple from A2 despite competing text. `classic-menu-import` checks the Paste states and New Name fields on menu.xlsx. On B3 it opens Link to this Range and checks a copyable workbook-local reference. A single cell still requires one unambiguous plain label. `classic-name-manager` and shell tests cover the [Comment field](https://support.microsoft.com/en-us/excel/use-the-name-manager-in-excel), scope, Undo, Redo and multiline XLSX reopen. `classic-menu-open-hyperlink` follows a saved internal link. Sort by value and Custom Sort check the region, headers, direction, review and Undo. `classic-cell-filter` checks keyboard navigation, value filtering, Undo and view switching. `classic-menu-filter-clear` checks Reapply availability, Clear from a data row and Undo. Host tests cover actual filter criteria, literal wildcards, colors and reopening two criteria. `classic-cell-review` checks Edit Note and Reply. | `classic-icon-sort-filter` puts the selected icon on top and filters by it; the color and font color sorts take the same path. Color sorts and filters are refused on styled tables. Quick Analysis and Get Data from Table/Range are disabled with reasons. Range links do not grant sharing access. Check the command after activation, single-cell competing labels and reference-like names on Windows (dc-971p.74). |

## Critical findings and cuts

1. **One edit must mean one thing.** `app.rs:136` handles bar Enter/Esc, while
   `grid/mod.rs:578` handles cell Enter/Tab/Esc. The bar does not handle Tab or advance on Enter.
   Reproduction: edit A2 to 20 in the bar, Enter (still A2); edit to 25, Tab (grid focused,
   authored input still 20, draft 25). This is a practical loss-of-control problem. Unify the
   edit session, focus and commit policy before adding formatting dialogs. Keep worksheet
   mutations in the controller and shared assist in the shared library.
2. **Provenance is useful, but currently too easy to miss.** Refused cells have hatching and
   “refused”; stale values have amber tint and the footer explains them. A calculated `#NAME?`
   or `#SPILL!` is a different state from refusal. Keep those distinctions. Show a short state
   chip near the active value, with a keyboard-openable explanation: what happened, which
   address/dependency blocks it, what can be done. Show a package owner only when actual typed
   data supplies one; do not infer it from an error string. See `cells.rs:302` and the shell
   footer at `app.rs:422`.
3. **Last-action text is not calculation state.** After switching to Manual and changing A1,
   B1 correctly shows a stale 10 while the action line can retain “Recalculated in … ms”.
   Worker startup/failure/pending state is mostly a root attribute (`port.rs:17`), not a useful
   visible readout. Separate current calculation state from historical timing and distinguish
   calculated coverage from Excel agreement. The app has no per-cell Excel oracle result from
   which to make a match badge.
4. **Imported appearance can change interpretation.** The plain grid conceals merges, emphasis,
   wrapped text and review context. This is more serious than a theme mismatch. `CellShown`
   (`cells.rs:61`) has number/conditional formatting but no ordinary style/merge/view payload;
   `grid/mod.rs:617` can only draw what it receives. Project styles/panes/merges through the
   existing host/worker route; do not patch CSS for particular fixtures.
5. **The shell spends scarce space on specialist controls.** Iterate/count/change are always
   visible, including a wide unlabelled-in-place 0.001 field. Hide limits until iteration is
   enabled or Calculation settings opened. Keep document/dirty state, file actions, useful
   history, calculation state and skin choice. Move byte counts, revisions, intent counts,
   allocator memory and open/edit milliseconds to Details. Footer status/tabs need a protected
   height; the desktop screenshots visibly squeeze them.
6. **Accessibility needs application semantics, not just Tab stops.** DOM inspection finds only
   tablist/tab roles in Calc: no grid/cell or tree/treeitem semantics and no live status/error
   announcement. Grid Tab cycles cells without an explicit keyboard exit. Canvas div chips and
   Ledger table rows are pointer-only selections. Notebook fields and Ledger selectors lack
   accessible names. Open is a label over a hidden input. Add a bounded semantic projection,
   focus restoration and a documented escape route; preserve discoverable browser alternatives.
   Strand token contrast tests are valuable but do not verify every composed/CF color pair.
7. **Narrow layouts need priorities.** At 390 px the mast takes several rows, wide audit tables
   need deliberate horizontal navigation, and OneCalc puts up to sixty catalogue entries before
   the input grid. Resizing the refused-cell scene from desktop leaves F1 mostly beyond the
   right edge and its explanation below the visible footer. Put result, problem and input ahead
   of discovery/diagnostics and reveal the active cell after viewport changes. The mouse-event
   grid handlers do not establish touch selection/drag parity; validate real touch/pointer and
   IME paths later instead of crediting a responsive CSS rule as working interaction.

Strand's petrol chrome, paper, amber focus and quiet teal structure are a good base. Keep them.
Use one spacing/radius system and meaningful state text. A custom icon shape or subtle border
must remain distinguishable without color. Never copy Microsoft's icons, artwork or trade dress.
Do not rebuild a ribbon merely to look like Excel: make the same work possible through a small,
searchable command surface, keyboard routes and honest unavailable reasons.

## Implementation order and done-when slices

**First: dc-971p.2, the edit session.** A person must be able to enter, amend, point, commit,
cancel and continue from either editor without changing the wrong cell or losing a draft.
Add real key/pointer cases to the existing smoke, checking authored source and undo effects as
well as displayed text. Include completion-open Esc/Enter/Tab, composition, rejected input and
cross-skin focus. This has more immediate value than another visual control.

The table is the recommended order. Tracker blocking links represent actual shared work
(entry before navigation; navigation before range clipboard; shared state before skin polish),
not a requirement to finish every grid feature before touching a small skin improvement.
Each bead contains detailed done-when criteria and validation on the existing route.

| Order / bead | Slice and closing result |
|---|---|
| 1 — **dc-971p.2** | Cell/bar edit contract: F2/Esc/Enter/Tab, point mode/F4, completion/IME and draft/undo/focus agree in both browsers. |
| 2 — **dc-971p.3** | Shared value-state explanation and shell: visible pending/refused/cache/stale/error distinctions, useful recovery, accessible semantics/announcements, safe dirty-work transitions and readable chrome at all three sizes. |
| 3 — **dc-971p.4** | Selection/navigation: region and viewport keys, range walks, hidden/full-grid edges, multi-area/axis selection and name/range navigation work through the real app. |
| 4 — **dc-971p.5** | External/internal clipboard, Paste Special and fill: real TSV/HTML, reference/style fidelity, conflict/cancel, series and one undo group. |
| 5 — **dc-971p.6** | Imported visual fidelity plus Format Cells: ordinary styles, wrapping, merges and width-dependent display; preview/undo and save/reopen retain intent. |
| 6 — **dc-971p.7** | Axis layout, panes, zoom and sheets: resize/auto-fit/hide/freeze, structural commands, tab lifecycle and retained view/selection. |
| 7 — **dc-971p.8** | Rule/review surfaces: explain/edit CF, keyboard DV and warning decisions, comment/note/link access with saved round trips. |
| 8 — **dc-971p.9** | Workbook Find/Replace/Go To, command context menus and trustworthy selection aggregates with keyboard access. |
| 9 — **dc-971p.10** | OneCalc: one main result, useful examples and input-first narrow layout, shared diagnostics, format/locale and fixture persistence/share; engine-free dependency checks continue to pass. |
| 10 — **dc-971p.11** | Atlas first among the other skins: actionable refusal/state overview and sheet navigation, complete reason access, optional diagnostics. |
| 11 — **dc-971p.12** | Ledger: accessible audit/recovery queue with reasons, source jumps, preserved filters and readable narrow rows; optional metadata stays optional. |
| 12 — **dc-971p.13** | Canvas: navigable dependency inspector with explicit omissions, range/blocker inspection, pan/zoom/reset and responsive details. Durable authoring cards remain a separately stated capability. |
| 13 — **dc-971p.14** | Tree: semantic keyboard outline, useful columns/search, persisted folds, spill/truncation access and shared source editing; hierarchy never changes formula scope. |
| 14 — **dc-971p.15** | Notebook: dependable block selection/editing and a blank-sheet creation/link flow, compact literals, cell-backed prose/order, bounded content projection and saved anchors/layout. |

Atlas and Ledger come before Canvas/Tree/Notebook because actionable calculation diagnostics
benefit every workbook immediately. Canvas next makes dependency reasoning useful; Tree then
organizes navigation; Notebook needs the largest change from inspection to authored presentation.
Do not present any of those later tasks as completed by the current views.

Coordinate OneCalc's feature work with **dc-wr9**, and reuse legacy interaction tests under
**dc-jnt.21/.22**. Document fidelity gaps connect to **dc-nn9**. Existing dc-09v, dc-6yw,
dc-gf0, dc-xib and dc-p96 are sources of implemented behaviour and fixtures, not evidence that
all Excel UI families are complete. Extend their routes instead of creating another evaluator,
graph, oracle, fixture generator or verdict system.

## Validation record for the initial review

- `cargo xtask app smoke calc`: **71/71 cases in Chrome and 71/71 in Firefox**, exit 0.
  Log: `~/codex-runs/smoke-calc-initial.log`. The existing runner built the local wasm bundle,
  started the calculation worker, drove real input and checked the page's fault record.
- `cargo xtask app smoke onecalc`: **27/27 in each browser**, exit 0.
  Log: `~/codex-runs/smoke-onecalc.log`.
- Screenshot/exploratory runner: **63 local and 63 published captures** (21 scenes × 3 sizes
  per build), plus three setup/supplemental images. Both final runs exited 0; each app's page
  fault record was empty. Observations: `~/codex-runs/ui-{local,published}-observations.json`.
  External 2×2 TSV was successfully placed on Chrome's OS clipboard with browser permissions;
  Ctrl+V in the grid answered “Nothing is copied to paste”, leaving H1 empty. This confirms
  the private-clipboard limitation separately from a browser permission denial.
- Supplemental local check of `features.xlsx`: A1/B2 computed font weight 400, B5
  `white-space: nowrap`, K1 a plain div; after scrolling 300 px, the stored frozen first row
  was absent. `~/codex-runs/ui-supplemental.json` includes these observations and Chrome's
  accessibility tree; `local-calc-features-scrolled-1440x1000.png` records the scrolled view.
- `cargo xtask corpus --oracle --no-capture`: exit 0, **21/21 workbooks compared**,
  **19,284 matched / 20,030 formula cells (96.27%)**; **659 fail** (652 mismatched,
  6 refused, 1 failed/missing), **73 external-link** and **14 circular-rule** cells counted
  separately, zero awaiting capture. These separate populations are not passes; the pass-rate
  denominator is all 20,030 formula cells. Log: `~/codex-runs/ui-corpus.log`; detailed existing
  reports: `target/corpus/summary.md` and `.json`. This is a baseline measurement, not an
  improvement claim or a new Excel capture. No product code changed, so there is no numerical
  before/after delta to attribute to this review.
- `cargo xtask check`: exit 0 on Linux; new-text scan, provenance scan and workspace build
  passed. Only docs/tracker changed, so the command correctly ran **no package tests**.
  Log: `~/codex-runs/ui-check.log`. `br dep cycles --json` reports no cycles.
- Windows per-commit checks, full sweep, live Excel, native shell, assistive-technology user
  tests and touch/IME device tests were not run here. Browser smoke success does not cover the
  missing behaviours listed above. All fourteen implementation slices remain open.
