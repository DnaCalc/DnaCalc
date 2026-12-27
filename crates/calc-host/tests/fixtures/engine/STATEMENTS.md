# Excel calculation statements and executable cases

## Summary

DNA Calc matches Excel on all 2,414 formula observations of the 64 cases, and on
all 2,133 of the 15 workbooks that followed from them. The first run, on
27 December 2026, matched 2,387 (98.88%). It exposed two differences, both
repaired the same day:

- **Row-major recalculation (7 mismatches).** In manual mode, Excel uses
  the old value of a cell that comes later in the range. DNA Calc calculated that
  precedent first. See [the forward chain](cw-order-forward/scenario.json)
  at step 4 and [the two-row block](ms-order-block/scenario.json) at step 3.
- **Long text in CHOOSE (20 mismatches).** With an array selector, Excel
  returns `#VALUE!` at 256 and 257 characters, while DNA Calc returned the text.
  Both agree at 255. [The boundary test](cw-lifting-width/scenario.json),
  [legacy and dynamic arrays](cw-lifting-legacy/scenario.json) and
  [the scalar and IF controls](ms-choose-text/scenario.json) isolate the difference.

See [what the first run found](#what-the-first-run-found), [the questions that
followed](#questions-that-followed) and the
[full index of tests and sources](#index-of-statements). To replay just
the five workbooks that differed, run this from the repository root.

```powershell
cargo xtask scenario --case cw-order-forward --case ms-order-block --case cw-lifting-width --case cw-lifting-legacy --case ms-choose-text --out target/statement-differences
```

## Sources

These 64 cases join the [engine corpus](README.md). They cover 33 sources. Each
`scenario.json` pairs a paraphrased statement and a link with a workbook, the
reason for the chosen inputs, and a sequence of operations. The expected values
come from Excel for Windows. A historical statement is a reason to try a case.
Excel's recorded behavior on the identified build determines the comparison.

Start with Charles Williams's [Decision Models](https://www.decisionmodels.com/)
and [Excel and UDF Performance Stuff](https://fastexcel.wordpress.com/). For the
historical comparison see Microsoft's [Excel 2003 Calculate reference](https://learn.microsoft.com/en-us/previous-versions/office/developer/office-2003/aa223802%28v%3Doffice.11%29)
and [notes on changes made in Excel 2003](https://learn.microsoft.com/en-us/office/troubleshoot/excel/statistical-functions-rsq).
The [Excel team's dynamic arrays post](https://techcommunity.microsoft.com/blog/excelblog/preview-of-dynamic-arrays-in-excel/252944)
extends the same questions to references that change shape.

## Run from the repository root

```powershell
# Replay the 64 cases against saved Excel readings. Add -Group cw or -Group ms to narrow the run.
pwsh -File tools/excel-session/statement-cases.ps1

# Reopen the same workbooks in a private Excel for Windows session, take new
# readings and replay them. The checked-in readings stay intact.
pwsh -File tools/excel-session/statement-cases.ps1 -FreshExcel

# The native runner can replay a single case without PowerShell or Excel.
cargo xtask scenario --case cw-order-forward --out target/order
```

The script prints a new directory under `target/statements`. Look in
`comparison/summary.json` for totals and `comparison/<case>.json` for each difference,
including the state, operation, address, Excel and DNA values, and provenance.
With `-FreshExcel`, the matching source, workbook and new observations are in
`cases/<case>/`. Inspect `raw/scenario-job.json` for capture errors.
If a local EXCatalog add-in blocks COM with its custom UI runtime error,
add `-DismissCatalogError` to the fresh run. This closes only that startup
notice in the newly launched test process and records the action in
`session/events.jsonl`. No add-in or security settings change.

The default command reports differences and fails on an incomplete run. Add
`-Strict` to fail on any reported difference, including formula text, sheet
order, constants and spill cells. For the
existing regression check use `cargo test -p workbook-cases`. It checks the
registered per-case counts and hashes and the completeness of these readings.
It permits improvements. A new difference can offset a repaired one in the
same case, so use the full difference reports to check a repair.

## What the first run found

The two runs on 2026-12-27 used Excel for Windows 16.0.20729.20116, Current
Channel, en-ZA, and DNA Calc at `21b0eb35b` with the scenario changes here.
Excel accepted every step. The second run reopened all 64 books in a fresh
Excel process. All 64 comparison reports and the summary matched byte for
byte. Counts below are for one run. State 0 is the open. The first operation
in `steps` produces state 1.

| Cases | Workbooks | States | Formula cells across states | Matched | Failed | Held matches |
|---|---:|---:|---:|---:|---:|---:|
| Williams | 26 | 234 | 897 | 884 | 13 | 143 |
| Microsoft | 38 | 303 | 1,517 | 1,503 | 14 | 134 |
| Total | 64 | 537 | 2,414 | 2,387 (98.88%) | 27 | 277 |

Seven comparisons differed after row-major calculation. The other 20
involved long text in array CHOOSE. There were no refusals or missing readings.
The 1,534 constant comparisons, 2,414 formula texts and 272 spill children all
matched. Counts include repeated observations of the same defect and its
downstream consequences. The suite was selected for edge cases, so its match
rate does not estimate the rate in ordinary workbooks.

| Case and Excel evidence | States | Cells | First difference |
|---|---|---|---|
| [cw-order-forward](cw-order-forward/excel.json) | 4, 5, 9 | B1, C1 at 4 and 9, B1 at 5 | In manual mode, after changing A1 from 2 to 7, one row-major pass produces 13, 12, 21 in B1:D1. DNA Calc already had 43, 42, 21. Subsequent passes converge. |
| [ms-order-block](ms-order-block/excel.json) | 3 | B1, C2 | In a two-row rectangle Excel reads the old B2 in B1 and the new B2 in C2. Excel returns 21 and 111. DNA Calc returned 91 and 181. |
| [cw-lifting-width](cw-lifting-width/excel.json) | 1, 2 | D1 | At 256 and 257 characters Excel returns #VALUE! for LEN over array CHOOSE. DNA Calc returned the length. |
| [cw-lifting-legacy](cw-lifting-legacy/excel.json) | 1–3 | C1, E1 | Dynamic and legacy array CHOOSE both show the error in Excel. DNA Calc returned text. Both IF controls return text. |
| [ms-choose-text](ms-choose-text/excel.json) | 2–4 | D1, E1, G1, H1 | Both referenced text and inline REPT show the split. The scalar CHOOSE control and 255-character case agree. A full calculation retains the difference. |

The [Microsoft method description](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder)
and [Williams's range notes](https://www.decisionmodels.com/calcsecretsg.htm) distinguish row order from
dependency order. The Excel job calls the specified method. In DNA Calc,
[`HostSession::calculate_row_major`](../../../../../crates/calc-host/src/row_major.rs)
calculates a range that way, for the object model and for the scenario runner.

## Questions that followed

The two differences left open where each rule ends. Fifteen more workbooks asked
Excel (the same build, en-ZA), in three rounds. The last round put fresh
questions after the rules were written down.

| Cases | What Excel answered |
|---|---|
| [row-major-then-f9](row-major-then-f9/scenario.json), [row-major-outside](row-major-outside/scenario.json), [row-major-dynamic](row-major-dynamic/scenario.json), [row-major-text-tables](row-major-text-tables/scenario.json) | Each formula runs once, in reading order, on the values the cells hold, also with spills and INDIRECT. The cells still wait for F9 afterwards. |
| [row-major-circle](row-major-circle/scenario.json), [row-major-circle-off](row-major-circle-off/scenario.json), [row-major-circle-passes](row-major-circle-passes/scenario.json), [row-major-circle-fresh](row-major-circle-fresh/scenario.json) | The same holds for circular formulas, with iteration on or off and whatever the maximum number of iterations. `=D1+1` in D1 goes up by 1 for each call. Range.Calculate leaves the circle as it is. |
| [circle-automatic](circle-automatic/scenario.json) | Under automatic calculation both range methods do what F9 does: every circle of the workbook goes on, wherever the range lies. DNA Calc reported a failure here. |
| [lifted-text-choose](lifted-text-choose/scenario.json), [lifted-text-others](lifted-text-others/scenario.json), [lifted-text-arrays](lifted-text-arrays/scenario.json), [lifted-text-errors](lifted-text-errors/scenario.json), [lifted-text-readers](lifted-text-readers/scenario.json), [lifted-text-fresh](lifted-text-fresh/scenario.json) | IFERROR and IFNA have the limit of 255 too when their first argument is an array: longer text counts as `#VALUE!`. ERROR.TYPE has it always. IF, IFS, SWITCH and the other functions asked have none. HYPERLINK gives every link of an array the first of its names. |

What no workbook here can show: how often a function is called, which needs a
function that counts, and what conditional formats do during a range calculation.

## Reading the evidence

- Numeric results are encoded as 16 hex digits of binary64 from Excel Value2.
  DNA Calc compares the bits directly. No decimal rounding or tolerance is
  applied. Error codes, logical values, text and spill boundaries matter too.
  In `ms-fp-residue` the three inputs differ by one unit in the last place
  (the spacing between adjacent representable numbers) around 0.3.
- The 43 observations on the `Draw` sheets of `cw-name-draw` and
  `cw-volatile-chain` compare type and whether the value changed. The engines
  have independent random streams. The other 2,371 formula observations use
  the regular exact comparison. Randomness also appears inside formulas that
  return exact Boolean relations, such as whether a branch reused a draw.
  Independent draws could coincide by chance.
- Held matches are values calculated earlier by DNA Calc and retained under
  manual mode. A saved Excel cache cannot earn a match. The replay checks
  workbook states after operations. It cannot prove a particular count of
  function invocations, scheduling order or dirty flags when the visible
  states are identical. For example, `cw-sumif-tail` tests whether an edit
  outside the written sum range changes the result.
- These cases are authored directly. To change one, edit its source and steps
  together, build the changed workbook in a new scratch folder with only its
  scenario, and follow [Taking the Excel readings](README.md#taking-the-excel-readings).
  A fresh comparison reuses the saved book, so use a new build for changed
  workbook definitions. Keep observed failures visible when reviewing the
  [recorded summary](summary.json).

## Index of statements

### Charles Williams

| Case | Statement to probe | Source section |
|---|---|---|
| [cw-branch-cycle](cw-branch-cycle/scenario.json) | IF and CHOOSE can skip unused expressions while IFS and SWITCH can evaluate them. | [Scalar IF, CHOOSE, IFS and SWITCH](https://fastexcel.wordpress.com/2023/01/03/short-circuiting-excel-formulas-if-choose-ifs-and-switch/) |
| [cw-branch-errors](cw-branch-errors/scenario.json) | An unused scalar IF or CHOOSE alternative can be skipped. | [Scalar short-circuiting](https://fastexcel.wordpress.com/2023/01/03/short-circuiting-excel-formulas-if-choose-ifs-and-switch/) |
| [cw-branch-logic](cw-branch-logic/scenario.json) | AND and OR can still evaluate later arguments after the logical result appears settled. | [IF(), CHOOSE(), AND(), OR()](https://www.decisionmodels.com/calcsecretsi.htm) |
| [cw-chain-rewire](cw-chain-rewire/scenario.json) | A formula may need a precedent that lies later in the current calculation sequence. | [Forward References](https://www.decisionmodels.com/calcsecretsc.htm) |
| [cw-cycle-multiple](cw-cycle-multiple/scenario.json) | The largest change in an iteration can govern convergence. | [Why circular references are slow to calculate](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) |
| [cw-cycle-order](cw-cycle-order/scenario.json) | Williams describes row-wise updates of unresolved cells during iteration. | [Why circular references are slow to calculate](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) |
| [cw-cycle-step](cw-cycle-step/scenario.json) | A switch can open a loop, and a one-iteration limit lets F9 advance it step by step. | [Controlling Circular References](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) |
| [cw-cycle-threshold](cw-cycle-threshold/scenario.json) | Iteration ends at a maximum pass count or when the largest update is less than the change threshold. | [Why circular references are slow to calculate](https://fastexcel.wordpress.com/2015/09/14/excel-circular-references-calculation-detection-control-and-removal/) |
| [cw-index-areas](cw-index-areas/scenario.json) | The fourth INDEX argument can select one of several areas on a sheet. | [The Reference form of INDEX](https://fastexcel.wordpress.com/2016/04/25/indirect-excels-most-evil-function/) |
| [cw-index-endpoint](cw-index-endpoint/scenario.json) | INDEX can supply the second endpoint of a range and affect recalculation at open. | [Volatile only at Workbook Open](https://www.decisionmodels.com/calcsecretsi.htm) |
| [cw-indirect-structure](cw-indirect-structure/scenario.json) | A text address in INDIRECT does not follow structural changes like a direct reference. | [Structural changes](https://fastexcel.wordpress.com/2016/04/25/indirect-excels-most-evil-function/) |
| [cw-lifting-legacy](cw-lifting-legacy/scenario.json) | Array selection can reuse a scalar branch value. Williams reports that the older IF text length limit was fixed. | [Lifting and the former text length limit](https://fastexcel.wordpress.com/2023/01/06/short-circuiting-in-array-formulas/) |
| [cw-lifting-once](cw-lifting-once/scenario.json) | An array IF evaluates a scalar branch once and reuses the result for the relevant elements. | [Lifting](https://fastexcel.wordpress.com/2023/01/06/short-circuiting-in-array-formulas/) |
| [cw-lifting-width](cw-lifting-width/scenario.json) | The former limit of 255 characters on array IF results has been removed. | [255 character limit in Lifting](https://fastexcel.wordpress.com/2023/01/06/short-circuiting-in-array-formulas/) |
| [cw-lookup-gap](cw-lookup-gap/scenario.json) | Approximate VLOOKUP can return a smaller key when an exact key is missing. | [The magic solution](https://fastexcel.wordpress.com/2012/03/29/vlookup-tricks-why-2-vlookups-are-better-than-1-vlookup/) |
| [cw-match-mixed](cw-match-mixed/scenario.json) | MATCH can distinguish numeric keys from numeric text in approximate searches. | [Mixed Numbers and Textual Numbers](https://fastexcel.wordpress.com/2011/09/18/does-match-handle-mixed-alphabetic-and-numeric-data-when-sorted/) |
| [cw-name-draw](cw-name-draw/scenario.json) | Different uses of a defined formula can cause separate evaluations. | [When names are evaluated](https://www.decisionmodels.com/calcsecretsb.htm) |
| [cw-name-retarget](cw-name-retarget/scenario.json) | A change to a name can make formulas using it need recalculation. | [Formula evaluation circumstances](https://www.decisionmodels.com/calcsecretsb.htm) |
| [cw-order-forward](cw-order-forward/scenario.json) | Excel 2007 introduced a separate row-major call for the older traversal order, distinct from dependency-aware Calculate. | [Calculate Selected Range](https://www.decisionmodels.com/calcsecretsg.htm) |
| [cw-range-forward](cw-range-forward/scenario.json) | Range.Calculate resolves dependencies inside the selection and leaves outside dependents alone. | [Calculate Selected Range](https://www.decisionmodels.com/calcsecretsg.htm) |
| [cw-range-stale](cw-range-stale/scenario.json) | A range calculation is local to the selected cells. | [Calculate Selected Range](https://www.decisionmodels.com/calcsecretsg.htm) |
| [cw-sheet-clean](cw-sheet-clean/scenario.json) | Since version 2308 a worksheet calculation clears the dirty flags of cells it calculates. | [Sheet Calculate Change, version 2308](https://fastexcel.wordpress.com/2024/02/24/sheet-calculate-change/) |
| [cw-sheet-roundtrip](cw-sheet-roundtrip/scenario.json) | Sheet calculation can read uncalculated values on other sheets and leave its own external dependents stale. | [Calculate Worksheet, Manual Mode](https://www.decisionmodels.com/calcsecretsg.htm) |
| [cw-sumif-rectangle](cw-sumif-rectangle/scenario.json) | SUMIF aligns the summed area to the criteria dimensions starting at the first sum cell. | [Excel’s Volatile Functions, SUMIF](https://www.decisionmodels.com/calcsecretsi.htm) |
| [cw-sumif-tail](cw-sumif-tail/scenario.json) | With a short sum_range, SUMIF still reads a rectangle as large as the criteria range. Williams reports different volatility for the two spellings. | [Excel’s Volatile Functions, SUMIF](https://www.decisionmodels.com/calcsecretsi.htm) |
| [cw-volatile-chain](cw-volatile-chain/scenario.json) | Direct dependents of a volatile formula recalculate on each recalculation. | [Dependents of Volatile functions](https://www.decisionmodels.com/calcsecretsi.htm) |

### Microsoft

| Case | Statement to probe | Source section |
|---|---|---|
| [ms-3d-membership](ms-3d-membership/scenario.json) | Sheets added within a 3-D span contribute to its aggregation. Moving them outside removes them. | [Insert or copy, move and delete sheets](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) |
| [ms-3d-reverse](ms-3d-reverse/scenario.json) | Passing the opposite end of a 3-D interval can replace one endpoint with an interior sheet. | [Move an endpoint](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) |
| [ms-aggregate-options](ms-aggregate-options/scenario.json) | Both options skip errors, but only option 2 also skips nested subtotals and aggregates. | [Options 2 and 6](https://support.microsoft.com/en-us/excel/functions/aggregate-function) |
| [ms-blank-types](ms-blank-types/scenario.json) | COUNTBLANK counts a formula returning empty text but excludes numeric zero. | [Remarks](https://support.microsoft.com/en-us/excel/functions/countblank-function) |
| [ms-choose-text](ms-choose-text/scenario.json) | An array index changes how CHOOSE evaluates its alternatives. | [Remarks, array selector](https://support.microsoft.com/en-us/excel/functions/choose-function) |
| [ms-cycle-break](ms-cycle-break/scenario.json) | A dependency that leads back to the formula is circular, including through another cell. | [Dependence, Dirty Cells, and Recalculated Cells](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-cycle-cross-sheet](ms-cycle-cross-sheet/scenario.json) | An iterative calculation can use the previous result to begin the next pass. | [Dependence, Dirty Cells, and Recalculated Cells](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-datatable-column](ms-datatable-column/scenario.json) | A one-variable data table substitutes each listed input into the calculation. | [Calculation Modes, Commands, Selective Recalculation, and Data Tables](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-datatable-grid](ms-datatable-grid/scenario.json) | A two-variable data table varies both inputs while producing one result grid. | [Calculation Modes, Commands, Selective Recalculation, and Data Tables](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-date-1900](ms-date-1900/scenario.json) | Excel retains a fictitious leap day in 1900 and its weekday calculations before March differ from the Gregorian calendar. | [More Information](https://learn.microsoft.com/en-us/office/troubleshoot/excel/wrongly-assumes-1900-is-leap-year) |
| [ms-dirty-branch](ms-dirty-branch/scenario.json) | The dependency chain must accommodate newly required precedents. | [Dependence, Dirty Cells, and Recalculated Cells](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-dirty-manual](ms-dirty-manual/scenario.json) | Excel tracks changes to dependencies even in manual mode. | [Calculation process](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) |
| [ms-dirty-same](ms-dirty-same/scenario.json) | Dependents can recalculate even when the intermediate value stays the same. | [Smart recalculation](https://learn.microsoft.com/en-us/office/vba/excel/concepts/excel-performance/excel-improving-calculation-performance) |
| [ms-dirty-type](ms-dirty-type/scenario.json) | Changes to data mark both direct and transitive dependents for recalculation. | [Dependence, Dirty Cells, and Recalculated Cells](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) |
| [ms-filter-empty](ms-filter-empty/scenario.json) | A filter with no matching rows needs a fallback to avoid an empty-array error. An error in its mask propagates. | [Notes](https://support.microsoft.com/en-us/excel/functions/filter-function) |
| [ms-fp-entry](ms-fp-entry/scenario.json) | Excel limits significant digits for decimal input. | [Precision](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-fp-overflow](ms-fp-overflow/scenario.json) | An out-of-range positive result can produce a numeric error. | [Maximum/Minimum Limitations](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-fp-residue](ms-fp-residue/scenario.json) | Excel can compensate for near cancellation in addition and subtraction. | [Example when a value reaches zero](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-fp-ties](ms-fp-ties/scenario.json) | A small addend can disappear when added to a much larger value. | [Precision](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-fp-underflow](ms-fp-underflow/scenario.json) | Excel does not store subnormal values and reports a result below its range as zero. | [Maximum/Minimum Limitations](https://learn.microsoft.com/en-us/office/troubleshoot/excel/floating-point-arithmetic-inaccurate-result) |
| [ms-intersection-reference](ms-intersection-reference/scenario.json) | The @ operator selects an aligned cell from a range but the upper left element from a value array. | [What is implicit intersection?](https://support.microsoft.com/en-us/excel/implicit-intersection-operator) |
| [ms-let-once](ms-let-once/scenario.json) | A LET binding can reuse the same computed value multiple times. | [Performance](https://techcommunity.microsoft.com/blog/excelblog/announcing-let/1233572) |
| [ms-linest-rank](ms-linest-rank/scenario.json) | LINEST may remove redundant predictors and adjust the degrees of freedom. | [Remarks on collinearity](https://support.microsoft.com/en-us/excel/functions/linest-function) |
| [ms-offset-name](ms-offset-name/scenario.json) | OFFSET can return a reference whose height comes from another expression. | [Description and height](https://support.microsoft.com/en-us/excel/functions/offset-function) |
| [ms-offset-window](ms-offset-window/scenario.json) | OFFSET produces a movable reference and rejects coordinates outside the grid. | [Remarks](https://support.microsoft.com/en-us/excel/functions/offset-function) |
| [ms-operator-power](ms-operator-power/scenario.json) | Negation and percent bind before exponentiation, and operators at the same level associate left to right. | [Operator precedence](https://support.microsoft.com/en-us/excel/calculation-operators-and-precedence-in-excel) |
| [ms-operator-reference](ms-operator-reference/scenario.json) | Excel evaluates reference operators before arithmetic. | [Reference operators](https://support.microsoft.com/en-us/excel/calculation-operators-and-precedence-in-excel) |
| [ms-order-block](ms-order-block/scenario.json) | CalculateRowMajorOrder traverses a rectangle in reading order, as older versions of Excel did for range calculation. | [Remarks](https://learn.microsoft.com/en-us/office/vba/api/excel.range.calculaterowmajororder) |
| [ms-product-coercion](ms-product-coercion/scenario.json) | SUMPRODUCT treats non-numeric array entries as zero and expects equal dimensions. | [Remarks](https://support.microsoft.com/en-us/excel/functions/sumproduct-function) |
| [ms-rsq-2003](ms-rsq-2003/scenario.json) | Excel 2003 changed the statistical algorithm to reduce numerical instability under large translations. | [Results in Excel 2003 and later versions](https://learn.microsoft.com/en-us/office/troubleshoot/excel/statistical-functions-rsq) |
| [ms-scope-2003](ms-scope-2003/scenario.json) | Calculate can target the application, a worksheet or a range. | [Excel 2003 VBA Language Reference, Calculate Method](https://learn.microsoft.com/en-us/previous-versions/office/developer/office-2003/aa223802%28v%3Doffice.11%29) |
| [ms-spill-groups](ms-spill-groups/scenario.json) | A SUMIF using spilled criteria can grow when a new unique key appears. | [Referencing the spill range using A1# notation](https://techcommunity.microsoft.com/blog/excelblog/preview-of-dynamic-arrays-in-excel/252944) |
| [ms-spill-obstacle](ms-spill-obstacle/scenario.json) | A blocked spill shows an error and can expand after the obstruction is removed. | [Spilling](https://techcommunity.microsoft.com/blog/excelblog/preview-of-dynamic-arrays-in-excel/252944) |
| [ms-spill-resize](ms-spill-resize/scenario.json) | A spill reference follows changes in the size of its source array. | [Referencing the spill range using A1# notation](https://techcommunity.microsoft.com/blog/excelblog/preview-of-dynamic-arrays-in-excel/252944) |
| [ms-subtotal-nested](ms-subtotal-nested/scenario.json) | SUBTOTAL excludes nested subtotals from a reference. | [Remarks](https://support.microsoft.com/en-us/excel/functions/subtotal-function) |
| [ms-sum-delete](ms-sum-delete/scenario.json) | Deleting a cell inside a SUM range can shrink the reference whereas explicit addition can retain a broken reference. | [Problems after deleting rows or columns](https://support.microsoft.com/en-us/excel/functions/sum-function) |
| [ms-table-resize](ms-table-resize/scenario.json) | Structured references follow changes in the data area of a table. | [Structured reference syntax](https://support.microsoft.com/en-us/excel/using-structured-references-with-excel-tables) |
| [ms-variance-2003](ms-variance-2003/scenario.json) | Excel 2003 also revised variance and standard deviation calculations to reduce cancellation. | [Conclusions, VAR and STDEV](https://learn.microsoft.com/en-us/office/troubleshoot/excel/statistical-functions-rsq) |
