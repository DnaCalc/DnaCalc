# Engine corpus: workbooks with step scripts, read after every step in Excel and in DNA Calc

Bead dc-h97ny. The oracle corpus recalculates each saved workbook once, from file open. These
scenarios change the workbook step by step (edit an input, edit a formula, insert rows, rename a
sheet, switch to manual and calculate, turn iteration on) and compare the whole workbook after
every step, so an engine error (stale cell, wrong order, missing recalculation, wrong spill
extent) shows as a difference at the step that caused it.

See [Excel calculation statements and executable cases](STATEMENTS.md) for the
cases drawn from Charles Williams, Microsoft, spreadsheet implementations'
issue trackers and mailing lists, GitHub Gists and creator posts. It links each case to
the statement it probes and explains how to replay the set or take fresh Excel readings.

One command: `cargo xtask scenario` replays every case in DNA Calc against the committed Excel
readings and prints the counts per case and per step kind. `cargo xtask scenario --case <name>`
runs one case; `--out <dir>` writes `summary.json` and one `<case>.json` with every difference;
`--record` writes `summary.json` here, the recorded numbers. A test of the command
(`committed_cases_are_no_worse_than_the_recorded_summary`) replays every case on each check of
xtask-harness and fails when a case matches fewer formula cells than recorded; when a case
matches more, record the better numbers with `--record`.
Excel readings are taken on Windows with `tools/excel-session/scenario-job.ps1` (see "Taking the
Excel readings").

## A case: `engine/<case>/`

| File | What |
|---|---|
| `scenario.json` | authored: the workbook spec Excel built the workbook from, the steps, compare options |
| `book.xlsx` | the workbook as Excel built and saved it; both sides open this file; where it is not kept, `excel.json` states no `book_sha256` and DNA Calc makes the workbook from `scenario.json` |
| `excel.json` | Excel's reading after open (state 0) and after each step |
| `excel-<build>.json` | only where another build of Excel answered differently: its reading. `cargo xtask scenario --build <build>` compares with it |

### `scenario.json`

```json
{
  "format": "dnacalc-engine-scenario/1",
  "case": "chain-edit",
  "shape": ["chain"],
  "description": "one line",
  "change_only_sheets": ["Rand"],
  "workbook": {
    "sheets": [
      {"name": "In",
       "cells": {"A1": 1.5, "A2": "text", "A3": true, "B1": "=A1*2", "C1": {"e": "#N/A"}, "C2": {"bits": "3ff8000000000000"}},
       "fill": [["B2:B50", "=B1+A$1"]],
       "arrays": [["D1:D3", "=A1:A3*2"]],
       "tables": [{"name": "Sales", "ref": "F1:H5"}]}
    ],
    "names": [{"name": "Rate", "refers_to": "=In!$A$1"}],
    "iteration": [true, 100, 0.001]
  },
  "steps": [
    ["set", "In!A1", 2.5],
    ["formula", "In!B1", "=A1*3"]
  ]
}
```

The `workbook` member is read by the Excel job only (it is how `book.xlsx` was made); DNA Calc
opens `book.xlsx` where it is kept. In `cells` a JSON number is a number constant (the exact double), a string
starting with `=` a formula (entered as `Formula2`), any other string a text constant, a boolean
a logical, `{"e": "#N/A"}` an error constant and `{"bits": "<16 hex>"}` a number by its bits.
`fill` enters one formula over a range the way Excel fills it (relative references adjusted from
the top-left cell); `arrays` are legacy array formulas (`FormulaArray`); a table is a list object
over `ref` with a header row; `"data_tables": [["C1:D6", null, "A1"]]` makes a data table over
the range with its row and column input cells (`Range.Table`), after the formulas are entered.

`"xll": ["ww8-async"]` names add-ins the case needs. The Excel job registers the XLL whose path
it is given for that id (`-Xll ww8-async=<path>`) before it builds or opens the workbook and
unregisters it afterwards; a case whose add-in is not given is not run. `ww8-async` is the P07
probe add-in (`crates/calc-engine/tests/fixtures/excel-calc-probes/P07/native-async.cpp`):
`AsyncUI(value, ms)` is an asynchronous function that answers `value` after `ms` milliseconds,
`XBefore(value)` and `XAfter(value)` answer their argument. Read through COM, Excel shows every
step with the calls returned (a property put comes back after them), so the states hold settled
values. `x5` is the X5 reference add-in (`crates/calc-xll-reference/native/owned.cpp`):
`X5.RtdValue()` calls `xlfRtd` for one topic of its own RTD server, which answers 1 on
connection and holds 42 a quarter of a second later.

DNA Calc's replay runs where no XLL loads, so it stands in for the add-in
(`tools/xtask-harness/src/scenario/standins.rs`, dc-iiv5d). The stand-in functions answer what
the add-in's functions answer; an asynchronous return is handed over before a state is read, the earliest
first; the stand-in RTD server gives 1 on connection, 42 in the first `wait` step that ends
2.25 s after it (the server's notification plus Excel's throttle interval), and ends a topic no
formula result reads any more. Time passes only in a `wait` step and with a delivered return.
The functions are registered as a loaded XLL's are (the session's callable table, under the name
and under `_xll.<name>`), and from there inwards everything is the product: the calling
formula's suspension, the token and its completion, the one RTD rule, the admission of an
update and of a disconnect. What the applications' own add-in host does (loading an XLL,
converting arguments, the RTD client's bookkeeping, what a cell shows while a call is out) is
not exercised by these cases; that is the parity suite of dc-26wtr. A case that names an add-in
the replay has no stand-in for is refused from the open.

`change_only_sheets` names sheets whose formula cells hold random or clock values (RAND, NOW and
what depends on them). Their values are not compared; what is compared is the type and whether
the value changed since the previous state, which shows what was recalculated.

### Steps

Each step is a JSON array: the operation, then its arguments. A cell or range is `Sheet!A1` or
`Sheet!A1:B2` (sheet names are plain; no quoting).

| Step | Meaning | Kind |
|---|---|---|
| `["set", cell, value]` | constant, as in `cells`; `null` clears | edit-input |
| `["type", cell, text]` | `Range.Formula`: Excel parses the text, as US English whatever the region | edit-input |
| `["formula", cell, "=..."]` | enter a formula | edit-formula |
| `["clear", range]` | clear contents | edit-input |
| `["insert-rows", sheet, first, count]`, `["delete-rows", ...]` | whole rows, 1-based | structure |
| `["insert-cols", sheet, first, count]`, `["delete-cols", ...]` | whole columns, 1-based | structure |
| `["add-sheet", name, position]` | new worksheet at 1-based `position` (`null`: last) | sheet |
| `["delete-sheet", name]`, `["rename-sheet", old, new]` | | sheet |
| `["move-sheet", name, position]` | the sheet ends up at 1-based `position` | sheet |
| `["name", name, "=refers to"]`, `["delete-name", name]`, `["rename-name", old, new]` | workbook names | name |
| `["sort", range, key, "asc"\|"desc", header]` | sort rows by the range's 1-based `key` column | range-op |
| `["fill-down", range]`, `["fill-right", range]` | first row or column fills the rest | range-op |
| `["copy", from, to]` | copy and paste all | range-op |
| `["calc-mode", "manual"\|"automatic"]` | | calc-control |
| `["calculate-row-major", range]` | Excel Range.CalculateRowMajorOrder: each formula of the range once, in reading order, with the values the cells hold. | calc-control |
| `["calculate"]`, `["calculate-sheet", sheet]`, `["calculate-range", range]`, `["calculate-full"]`, `["calculate-rebuild"]` | | calc-control |
| `["iteration", true\|false]`, `["max-iterations", n]`, `["max-change", x]` | one application property each (Excel calculates after each put) | iteration |
| `["data-table", range, row_input, column_input]` | `Range.Table`; an input is a cell or `null` | data-table |
| `["table-resize", table, range]` | | table |
| `["wait-async"]` | wait until the case's add-in has no asynchronous call in flight | async |
| `["wait", ms]` | let time pass (an RTD update, Excel's throttle interval) | async |

### `excel.json`

```json
{"format": "dnacalc-engine-scenario-excel/1", "case": "chain-edit",
 "scenario_sha256": "...", "book_sha256": "...",
 "environment": {"excel_version": "16.0", "excel_build": "...", "channel": "...", "cpu": "...", "lane": "eg2", "time": "..."},
 "states": [
  {"step": 0, "op": ["open"], "sheets": [
    {"name": "In", "cells": {"A1": "n:3ff8000000000000", "B1": "n:4008000000000000"},
     "formulas": {"B1": "=A1*2"}, "spills": {"D1": "D1:D3"}}],
   "counts": {"cells": 2, "formulas": 1, "spills": 1}, "digest": "<sha256>"},
  {"step": 1, "op": ["set", "In!A1", 2.5], "sheets": [
    {"name": "In", "cells": {"A1": "n:4004000000000000", "B1": "n:4014000000000000"},
     "cells_gone": [], "formulas": {}, "formulas_gone": [], "spills": {}, "spills_gone": []}],
   "counts": {"cells": 2, "formulas": 1, "spills": 1}, "digest": "<sha256>"}
 ]}
```

State 0 is the workbook after Excel opened a copy of `book.xlsx` (named `book.xlsx` too) with
automatic calculation and the iteration settings of the spec (`environment.assigned_at_open`
lists the application settings the job had to assign, each of which calculates); state *k* is
after step *k*. Each state also has `calculation_state`, Excel's `Application.CalculationState`
after the step (0 done, 1 calculating, 2 pending: cells wait for a calculation, as after an edit
under manual calculation). `sheets` lists every sheet in workbook order. For a sheet whose name the previous
state also had, `cells`, `formulas` and `spills` hold only what differs from that state and the
`*_gone` lists what is no longer there; for any other sheet (state 0, a new or renamed sheet)
they hold everything. `counts` and `digest` are of the full state, so a reader checks what it
rebuilt: the digest is the SHA-256 of the UTF-8 lines `V\t<sheet>\t<cell>\t<value>\n`,
`F\t<sheet>\t<cell>\t<formula>\n` and `S\t<sheet>\t<cell>\t<range>\n`, all V lines, then all F
lines, then all S lines, each group in sheet order and then row by row (row, then column).

- `cells`: every non-empty cell of the used range, constants included. A value is `n:<16 hex
  digits>` (the binary64 bits of `Value2`), `s:<text>`, `b:1` or `b:0`, or `e:<code>` with Excel's
  error number (2000 #NULL!, 2007 #DIV/0!, 2015 #VALUE!, 2023 #REF!, 2029 #NAME?, 2036 #NUM!,
  2042 #N/A, 2043 #GETTING_DATA, 2045 #SPILL!, 2046 #CONNECT!, 2047 #BLOCKED!, 2048 #UNKNOWN!,
  2049 #FIELD!, 2050 #CALC!, 2051 #BUSY!).
- `formulas`: the cells Excel lists as formula cells (`SpecialCells(xlCellTypeFormulas)`), with
  `Formula2` as Excel shows it.
- `spills`: the spill range (`SpillingToRange`) of each formula cell that spills, as `A1:B3`.

A step Excel refused is recorded as `"error": "<message>"` in its state, with the workbook read
as it then is.

## What is compared and how it is counted

Per state, over every cell Excel lists as a formula cell (and every cell DNA Calc holds a formula
in that Excel does not):

- **matched**: same type and same bits or text or error, and for a spilling cell the same spill
  range. Only a value DNA Calc calculated counts: a file cache never matches. A value DNA Calc
  holds from an earlier calculation of its own while calculation is manual (Excel shows its old
  value too) matches and is counted apart as *held*.
- **mismatched**: a different value, type, error or spill range, or a formula on one side only.
- **refused**: DNA Calc returns a typed not-modelled refusal for the cell, or refused the step
  (then every formula cell from that step to the end of the case is refused).

pass = matched; fail = mismatched + refused, over all formula cells of all states. Constants are
compared too and reported apart (a difference there means the step itself did something else in
DNA Calc than in Excel), as are formula texts.

## Taking the Excel readings

    $env:DNACALC_EXCEL_SESSION = '<session dir>'
    pwsh tools/excel-session/on-private-desktop.ps1 -Command "& tools/excel-session/scenario-job.ps1 -Cases <dir or case dirs> -OutDirectory <new raw dir>" -Log <log> -GuardOut <guard.json> -SessionRoot <session dir>

For each case the job builds `book.xlsx` from the spec when the case has none (saved under the
raw directory, never anywhere else), opens a copy of it, replays the steps and writes
`excel.json`. `-Install` copies new `book.xlsx` and `excel.json` files into the case directories, and keeps the answer of
another build that differs as `excel-<build>.json` (`install-answer.ps1`).
`make-scenarios.py` writes the generated cases' `scenario.json` files (all cases but
`cw-*`, `ms-*`, `gc-*`, `lo-*`, `gist-*`, `creator-*`, `other-*`,
`row-major-*`, `lifted-text-*` and `circle-automatic`, which are authored directly, `probe-basic`, `random-*`, whose generator is retired, and `fuzz-*`, which come from
`cargo xtask workbook-fuzz questions`); a case whose `scenario.json` changed needs a new `excel.json`, and a new
`book.xlsx` when its `workbook` member changed. `-SaveStates` keeps a copy of the workbook after
every step for triage; never take readings with it (a save calculates circular cells).
