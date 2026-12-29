# A range write that ends at a table heading skips the amount above it

**Open · 2026-12-29 · DNA Calc**

A macro sets two cells to 35 and completes without error. Only the table heading changes. The amount above it stays at 10, so a formula doubling it shows **20 instead of 70**, even after opening the saved copy and rebuilding the calculation.

## Reproduce

Run the [case and control](cases/header-write.txt) from DnaCalc with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh header-write
```

Put 10 in B2 and `=B2*2` in E1. Create a table at B3:C4 with headings Sales and Tax and a row of sevens. Compare the following writes in separate workbooks. Save each as an XLSM copy, open it and call `CalculateFullRebuild`.

| Assignment of 35 to `Value2` | B2 | B3 heading | E1 | E1 after reopening and rebuilding |
|---|---:|---|---:|---:|
| B2 then B3 | 35 | 35 | 70 | 70 |
| B2:B3 in one call | **10** | 35 | **20** | **20** |

**Expected:** both writes cover the same two cells. Only B3 is a table heading. Its conversion to a column name is no reason to omit the ordinary number in B2. No events or intervening calculation results determine the second input. The existing [range write test](../../../crates/calc-host/tests/automation.rs#L6936-L6984) checks the whole table, its body and its headings separately. It never crosses the boundary.

Both interpreter and JIT requests gave the table above on a clean isolated build of master `278a68fb4147d0d954cb6c0c8b82d635f5a2d31e`, Linux, en-US, automatic calculation, ordinary in-memory macro workbook. The copy's `xl/tables/dnaTable.xml` has `name="35"` for the first column. `xl/worksheets/sheet1.xml` has `<c r="B2"><v>10</v></c>` and `<c r="E1"><f>B2*2</f><v>20</v></c>`. The missing write precedes saving. No live Excel run.

## Where to look

The [table pre-step](../../../crates/calc-host/src/automation/mutation.rs#L643-L734) renames the columns intersecting the write. It then [returns Done if the selection ends on the header](../../../crates/calc-host/src/automation/mutation.rs#L734-L745), or leaves only rows below it. [Done skips the ordinary write](../../../crates/calc-host/src/automation/mutation.rs#L1473-L1485), including B2.

Check cells beside the headings too. With the same table, assigning `Array(19,"Sales","Cost",105)` across A3:D3 changed Tax to Cost but left A3 and D3 at their original 10 and 70. A sum of the outside amounts gave 80 instead of 124. This is a direct macro assignment, distinct from the [manual clipboard case](paste-header.md). Found while checking `0a6884cb4`; no matching report found under dc-piw0.10, dc-oxh8w or the previous reviews.
