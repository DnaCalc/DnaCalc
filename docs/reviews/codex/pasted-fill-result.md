# Pasting a fill leaves a sum marked Calculating

**The workbook says calculation is done. The cell still says Calculating, and Save leaves its answer out of the XLSX.** The sheet continues to show the correct number. A reader of saved values alone gets no number. Calculate before saving restores it.

## Two pink cells show the difference

1. In a blank workbook with Automatic calculation, put `7` in A1 and `=A1+5` in B1. Give B1 a pink fill (`#FFC7CE`). B1 shows 12.
2. Copy B1. On A1 choose **Paste Special → Formats**. Save. For the control, give A1 the same pink fill directly instead of copying it.
3. Read B1 from the file before recalculating. Then calculate the original workbook and save again.

| How A1 became pink | B1 in Classic's workbook data | Workbook state | Saved answer | Saved after Calculate |
|---|---|---|---:|---:|
| Direct fill | 12, calculated | Done | 12 | 12 |
| Paste Formats | 12, **Calculating** | Done | **absent** | 12 |

Both cells have the same contents and fills by either route. No calculation is running or waiting for a turn. B1 reads only the number in A1, so both routes should leave it current. Rebuilding either file gives 12. This is a false calculation status with a consequence for saved values, not a wrong sum or a lost formula.

## The cell and the workbook disagree about what needs calculation

[Paste Formats and Format Painter](../../../crates/calc-skin-host/src/batch.rs#L1648-L1656) can give the destination a [cell-specific format](../../../crates/calc-host/src/copy.rs#L2135-L2144). Changing a fill by hand also [updates such a record if present](../../../crates/calc-host/src/format.rs#L1732-L1751). In the larger trials, every false Calculating status followed a change to a cell with this record. Reopening before changing its color removed the difference.

The likely split is in the engine. A [SetFormat region](../../../crates/calc-engine/src/edit.rs#L824-L832) puts [readers up for rechecking](../../../crates/calc-engine/src/edit.rs#L872-L879) and counts as a [write](../../../crates/calc-engine/src/edit.rs#L1423-L1430). The [stale list](../../../crates/calc-engine/src/state.rs#L1534-L1546) includes results that fail that check. The [automatic work queue](../../../crates/calc-engine/src/state.rs#L1247-L1252) and [Done check](../../../crates/calc-host/src/state.rs#L1340-L1355) do not ask the same question. The [port](../../../crates/calc-skin-host/src/query.rs#L1284-L1301) reports Calculating for those stale cells. [Automatic Save](../../../crates/calc-host/src/save.rs#L523-L529) deliberately omits stale results. The inconsistency starts before Save.

The [full-precision test](../../../crates/calc-engine/tests/engine_review.rs#L1177-L1190) checks that the format requires no work. Also check that the reader stays current. Unlike the [CELL recordings](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L3628-L3636), this involves no format-reading function or number format change. The [earlier subtotal report](missed-subtotal.md) concerned a missed update to a subscriber in Manual. Here a fresh read in Automatic already disagrees with the workbook.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh pasted_fill_result target/pasted-fill-review
```

The [case](cases/entry.rs#L2598-L2669) checks both fills, the displayed numbers, the idle session, ordinary Save, the initial value on reopening, a rebuild and Calculate before a second Save. The last comparison failed on clean isolated builds of master `8f5c7ec3a`, `1767a052a` and `ddf70ff07d9bc38359e0cbc58f8519b789240542` on Linux x86-64. I used Classic's workbook port, without a browser or live Excel. Calculating is the status the port returns, not a claim about text painted on the grid.

In 192 further trials on `8f5c7ec3a` I varied the fill, font color or bold, the formula, when it was entered, a second reader, opening again before the next format change and the way the format arrived. I used a separate source cell with the same number. In 24 files Paste Formats or Format Painter omitted the result immediately. In 72 files changing the style again after either command or Paste All omitted it. These counts refer to saves, not distinct trials. Undo and Redo of that second change both left the readers stale in those 72 trials. Changing 7 to 29 gave 34 as expected.

Compared 432 saved files with 144 direct-format controls. In 96 pairs the **only** differences in all unpacked parts were the missing `<v>12</v>` and, where present, `<v>36</v>` for `=B1*3`. The separate `=C1+2` kept 9. The other 336 pairs agreed, including every pair saved after Calculate.
