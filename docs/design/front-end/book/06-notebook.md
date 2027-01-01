# Part VI. Notebook

Clusters: `CL-06-01`–`CL-06-12` · Governing decisions: `D-06`, `D-12`, `D-23`, `D-28`, `D-55`–`D-58` · Mockups: [Pro 21 NC01](http://127.0.0.1:8720/p21/notebook-compute.html#NC01)–[Pro 21 NC07](http://127.0.0.1:8720/p21/notebook-compute.html#NC07), [Pro 21 F03](http://127.0.0.1:8720/p21/notebook.html#F03), [Pro 21 N01](http://127.0.0.1:8720/p21/notebook.html#N01), [Pro 21 N02](http://127.0.0.1:8720/p21/notebook.html#N02), [Pro 21 O03](http://127.0.0.1:8720/p21/workbook.html#O03), [Pro 21 S03](http://127.0.0.1:8720/p21/storyboards.html#S03)–[Pro 21 S05](http://127.0.0.1:8720/p21/storyboards.html#S05)

---

## 6.1 A Notebook that Works Like Jupyter, on a Live Engine (`CL-06-01`, `D-06`)

Rebuilt on 2026-12-28, after Govert's request for the look, feel and keys of Jupyter in VS Code. What this section says is
what is built; the mockups [Pro 21 NC01](http://127.0.0.1:8720/p21/notebook-compute.html#NC01) and
[Pro 21 NC03](http://127.0.0.1:8720/p21/notebook-compute.html#NC03) show the older drawing.

### 6.1.1 A view of a spreadsheet, or a calculation app of its own

It is both, and the two halves are kept apart by what a cell of the Notebook *is*:

| | The Notebook's own cell | A linked worksheet cell |
|---|---|---|
| Made by | typing in the Notebook | **Start with selected cells**, or a draft from the workbook |
| Known by | its name (`Flights`), or nothing | its address (`Budget!B4`), and the label to its left |
| Where it is kept | on a worksheet of the Notebook, hidden until the person ticks it | where it always was |
| Edited as | a cell of a notebook: name, `=` and formula in one text | the worksheet cell, with arrow keys that point at cells |
| Deleting it | clears the cell | only takes it off the page |

Somebody who starts in an empty Notebook never meets an address, a sheet or a grid, and still gets a workbook that Excel opens. Somebody
who comes from a model sees that model's cells. Addresses, **Show in the grid** and the tick for the hidden worksheet are in the side
panel, so the worksheet is one press away and never in the way.

Deleting a Notebook takes it off the list and asks what happens to its worksheet: delete it, leave it hidden or unhide it. When
formulas elsewhere read that worksheet, the question says so. Whatever is chosen is one step of Undo.

**The Name Box and the formula bar are not shown over the Notebook.** They follow the worksheet's selection, so what was typed in the
bar went to a cell that nobody could see. A view says this with `ViewLayout.own_entry`; the bar stays over views in which the selection
of the worksheet is what the person works on.

### 6.1.2 What was taken from Jupyter, and what was not

Taken, from Jupyter as VS Code shows it:

- One column of cells. A chosen cell has a blue bar at the left; an open one has a border round its text as well. Nothing moves when a
  cell is chosen: its buttons lie over the top edge and hold no space of their own.
- **+ Formula** and **+ Text** between two cells, and always after the last. There is room to scroll the last cell up.
- Two modes with Jupyter's keys. `Enter` opens a cell and `Esc` leaves it. `Shift+Enter` runs and goes on (after the last cell it opens a
  new one), `Ctrl+Enter` runs, `Alt+Enter` runs and opens a cell below. In an open cell `Enter` starts a new line.
- Between cells: `A` and `B` add above and below, `M` and `Y` make text or a formula, `J`, `K` and the arrows choose, `D` `D` deletes, `C`,
  `X`, `V` and `Shift+V` copy, cut and paste, `Z` and `Shift+Z` undo and redo, `O` folds the result, `L` shows line numbers, `H` shows the
  help panel. Keys pressed while a change is on its way wait for it, so quick typing loses nothing.

Not taken:

- **Run numbers (`[3]`), stale results, Restart and Run all.** People's strongest complaint about notebooks is state that no longer
  matches the page. Every formula cell here is a real workbook cell, so a change reaches everything that reads it at once, in any order on
  the page. The run button shows only on a cell with text that has not been run (`R-18`, `R-26`).
- **Code that runs only when asked, as the first sight of an answer.** A line under the open cell shows the result while the formula is
  typed. This is why a plain `Enter` can be a new line and still leave nothing unanswered.

### 6.1.3 What only this engine can show

- **Live result while typing**, calculated by the engine without entering anything (`EvaluateDraftPart`).
- **Names for results.** `Flights = 4 * 850` names its result; the name before a cell can be typed over, and formulas that read it follow.
- **Reads and read by.** The cells that the chosen one reads, and those that read it, are marked in the gutter and listed in the panel.
- **A press on another result** writes its name into the open formula where a reference can stand.
- **A short glow** on each result that a change reached.
- **Parts** shows each part of a formula with its value, and `F9` works out the marked part.
- Arrays with rows and sorting, sliders, dropdowns and charts of the workbook, and text with live values (`{=Total}`). A value in a
  text stays with its cell: it follows when the cell moves or its name or worksheet is renamed in the Notebook, and it says so when
  the cell is gone. A name renamed in the Name Manager is not followed yet.

### 6.1.4 Unrun text

`Esc` in a cell with changed text keeps the text as "not run yet": for a formula beside its earlier result, for a new cell as a cell without
a result. The text is saved with a new cell. **Revert cell** throws a change away. A formula that the workbook refuses comes back into its open
cell with the reason in the status bar `[P21-0023]`.

There is no separate Read mode (`D-06`). A page that hides its formulas is an App ([Part VIII](08-app.md)).

### 6.1.5 The help panel

**Keys and help** (`H`, and a button in the toolbar) opens a panel that a person can move or close. It is open the first time in a wide
window. It has buttons that insert each kind of cell, what the chosen cell reads and is read by, and the keys. The keys between cells are
commands, so a press on a line does what the key does, and a key that was changed in the settings shows as changed.

---

## 6.2 First-Visit Card, Backing-Sheet Column-Lane Allocator, and Named Cells (`CL-06-02`–`CL-06-05`, `D-55`, `D-56`)

See [Pro 21 NC02 — Write the formula; name its result](http://127.0.0.1:8720/p21/notebook-compute.html#NC02), [Pro 21 NC05 — A function is a workbook name](http://127.0.0.1:8720/p21/notebook-compute.html#NC05), and [Pro 21 NC06 — A spill conflict, made concrete](http://127.0.0.1:8720/p21/notebook-compute.html#NC06).

### 6.2.1 The Empty Notebook (`CL-06-02`, `D-55`, `R-20`, `R-43`)

A workbook without a Notebook shows one open cell, ready to be typed in. Looking at it changes nothing in the workbook: the hidden
worksheet is made when the first formula runs. Below the cell are two other ways to begin `[P19-FABLE-0053, P21-0036, D-55]`:

1. **Start with selected cells**, for example a result such as `Summary!B7`, with what it reads.
2. **Draft from workbook structure**, a proposal that is kept or left.

### 6.2.2 Owned vs. Referenced Cells and Column-Lane Backing Sheet (`CL-06-03`, `CL-06-04`, `D-56`, `R-22`)

Every computing cell in Notebook is a real Excel cell (`R-22`—zero floating non-Excel math) `[P19-NEON-0212]`:

- **Single-anchor dynamic arrays by default (`D-56`):** Newly authored Notebook computation steps (`NC01`–`NC05`: `FILTER` -> `GROUPBY` -> `PIVOTBY` -> `SORTBY` -> chart -> `LET`) are single-anchor dynamic-array or scalar cells (`FRAMING-0146`, `P21-0035`), while existing multi-cell relative runs linked from sheets like `Budget!Monthly!B8:M8` render as unified **Run Cards** whose edits pass through the Preview Seam as one atomic step (`D-56`). Missing `if_empty` on `FILTER` produces real Excel `#CALC!`, propagated cleanly via explicit `IF(ISERROR($A$10),$A$10,...)` guards so zero stale prior tables or charts remain visible `[P21-0025]`.
- **Scalar zone + vertical array column lanes (`Placement`, `NC06`):** The result's shape decides where a new formula goes, so nobody is asked. When a changed formula no longer fits its place, it moves and keeps its name. On the backing sheet (hidden, and shown with a tick in the Notebook; `Sales!Notebook`), `Placement` allocates bound inputs in `B2:B6`, scalar formulas above row 10 (`J2`, `J5`), notes in column `Y`, and dynamic-array spills in **separate vertical column lanes** starting at row 10 separated by spacer columns (`A:G` `scopeOrders`, `J:K` `byRegion`, `M:N` `byMonth`, `Q:R` `rankedOrders`, `U:V` `chartData`) so downward spill growth across 25,000 rows never collides `[P21-0017]`. Opening Classic side-by-side (`Ctrl+Alt+0`, `NC06`) outlines each worksheet anchor mapped 1:1 to its Notebook cell `[P21-0033]`.
- **Output naming & jump-to-producer (`NC01`, `NC02`):** Each output name binds to a workbook Defined Name (`scopeOrders =Notebook!$A$10#`); typing over the name before a cell renames it with Excel syntax/conflict validation and atomic downstream reference updates (`ModelChange::RenameName`) while keeping the cell anchor fixed, and clicking any Defined Name in a later formula or prose jumps straight to its producing cell `[FRAMING-0147, P21-0018, P21-0019]`.
- **Reusable `=LAMBDA(...)` function cells (`CL-06-05`, `NC05`):** Defining `MarginPct =LAMBDA(revenue,cost,IF(revenue=0,0,(revenue-cost)/revenue))` creates a workbook-scoped Defined Name rendered as a distinct **Function Cell** displaying its callable signature (`MarginPct(revenue, cost)`) rather than a fake scalar from an uncalled sheet cell, callable from any sheet `[FRAMING-0149, P21-0030]`.

---

## 6.3 DataFrames, Prose Live Chips, Controls, `#SPILL!` Recovery, and Live Tree (`CL-06-06`–`CL-06-09`, `D-57`)

See [Pro 21 N01 — Complete-scope data frame](http://127.0.0.1:8720/p21/notebook.html#N01), [Pro 21 NC04 — A live tree, inside the chain](http://127.0.0.1:8720/p21/notebook-compute.html#NC04), and [Pro 21 S05 — Blocked spill recovery](http://127.0.0.1:8720/p21/storyboards.html#S05).

1. **Windowed `DataFrame` & `View only` vs. `Changes the Table…` (`CL-06-06`, `D-57`, `R-20`, `R-44`):** Tables and dynamic arrays render with column types, sticky headers/totals, and a compact virtualised row window (`20` rows default, expandable to `200`/page) explicitly badged `"Showing 1–20 of 4,147 rows"`, while `FILTER`, `GROUPBY`, `PIVOTBY` (retaining its real month-header spill row without inventing extra months), `SORTBY`, `Find`, and aggregates evaluate across **all 25,000 source rows** `[FRAMING-0139, P19-CARBON-0191, P19-FABLE-0456, P21-0016, P21-0020]`. Column sort/filter clicks default to explicitly badged **`View only`** (`Rows` query—leaving Excel Table row order and positional references untouched), with a segregated **`Changes the Table…`** menu action that previews affected row shifts and commits with full Undo (`D-57`) `[P21-0039, P21-0040, D-57]`.
2. **Markdown `RichProse`, live `{=Name}` chips, controls, & shared RTD (`CL-06-07`, `R-21`, `R-27`, `R-45`):** Prose cells (`Source Serif 4`, 68 ch) embed live cell quotations inserted via `=` or `Insert value` (`{=Inputs!B3}`, formatted with the source cell's number format and showing a source link on focus; typing arithmetic inside prose offers to allocate a backing cell instead) `[FRAMING-0150, P19-FABLE-0055, P19-FABLE-0457, P19-GPT-0016, P19-GPT-0257, P19-NEON-0029, P19-NEON-0211]`. Inline controls (dropdowns, date-range sliders `Notebook!B2:B5`) write directly to ordinary cells, and live RTD cells (`Report!E2` `LARK` feeding `Notebook!J5`) share one subscription stream with Inspector (`I02`), clean up observers on navigation, and mark valuations `stale`/unavailable during feed outages without touching historical order totals `[P21-0024, P21-0027, P21-0029, P21-0041]`.
3. **Honest `#SPILL!` obstruction & 1-step relocation (`CL-06-08`, `R-29`, `NC06`, `S05`):** Calculation never triggers hidden sheet edits: if a growing `FILTER` hits an obstructing cell (`A16` in `NC06`, or `Summary!A21` blocking `A20` in `S05`), `#SPILL!` appears honestly and the Notebook offers previewed, undoable 1-step repairs—relocating only the obstructing cell/name (`reviewNote` `A16 -> Y10`, disabled if `Y10` is occupied) or relocating the array lane via Excel cut-and-paste `[P19-GPT-0018, P19-GPT-0259, P21-0031, P21-0032]`.
4. **Read-only Formula Lens & inline Live Tree extension (`CL-06-09`, `NC04`, `R-5`–`R-7`, `C-9`):** Formula Lens (`Alt+Shift+L`) displays readable terms alongside exact syntax without rewriting formulas or collapsing `RAND()+RAND()` (`Push-back #3`), while any `LET` or nested formula cell expands an inline **Live Tree** (`dnakode.live-tree` extension, `NC04`) showing each binding's current value, explicitly labelled `Formula parts` (the button says `Parts`) rather than execution order `[FRAMING-0152, P19-GPT-0090, P19-GPT-0235, P19-GPT-0236, P19-GPT-0237, P19-GPT-0308, P21-0026, P21-0038]`.

---

## 6.4 `Vertical` vs. `Pipeline` Layout, Accessibility, Clipboard, and Printing (`CL-06-10`–`CL-06-12`, `D-58`)

See [Pro 21 N02 — Cross-sheet horizontal pipeline](http://127.0.0.1:8720/p21/notebook.html#N02), [Pro 21 NC07 — Chain write-up & print handoff](http://127.0.0.1:8720/p21/notebook-compute.html#NC07), and [Pro 21 O03 — Notebook print](http://127.0.0.1:8720/p21/workbook.html#O03).

- **`Vertical` <-> `Pipeline` (`Alt+P`, `D-58`, `R-19`, `R-23`):** Pressing **`Alt+P`** switches between **Vertical** chain flow and horizontal multi-stage **Pipeline** flow (`Inputs -> Monthly -> Summary`, `N02`), connecting stages with live precedent rails, marking pending downstream cards `Previous result` during recalculation, and storing arrangement purely in `urn:dnacalc:views:v1` (`saved, layout edited`) `[P19-CARBON-0060, P19-CARBON-0190, P19-FABLE-0054, P19-NEON-0053, P19-NEON-0213, P21-0042, D-58]`.
- **Accessibility, clipboard, & A4 portrait print (`R-24`, `R-47`, `O03`):** Headings map to semantic `h1`–`h4`, formula items announce name/formula/dimensions/bounds to screen readers, `200%` zoom reflows prose with zero horizontal page scroll while DataFrames scroll internally (`R-47`), copying to external apps exports resolved rich HTML + Markdown + vector SVG charts (`R-24`), and `Ctrl+P` typesets an A4 portrait document with repeating table headers, windowed-row count disclosures, and an optional formula/anchor appendix `[P19-CARBON-0033, P19-CARBON-0096, P19-FABLE-0061, P19-FABLE-0199, P19-FABLE-0459, P19-NEON-0030, P19-NEON-0088, P19-NEON-0214]`.
