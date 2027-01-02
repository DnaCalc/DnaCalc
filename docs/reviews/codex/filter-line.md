# Fill Right changes a sparkline on a filtered-out row

**One Ctrl+R can erase a chart without changing a single number.** If the hidden cell to its left has a sparkline too, the chart can instead show a rise to 47 where the observations fell to 11. The change survives saving and reopening. Filling the visible rows separately kept the chart in these examples.

## A fill that should change nothing

Enter this list in A1:C4 on a blank Classic worksheet. In D1 put `=SUM(C2:C4)`. It gives 46.

| Site | Before | After |
|---|---:|---:|
| Lake | 11 | 11 |
| Hill | 22 | 22 |
| Lake | 13 | 13 |

1. Enter 29, 29, 47 in J9:L9. Insert a line sparkline in C3 for J9:L9. Leave the 22 in place.
2. Filter the list to Lake. Select B2, press Shift+Right and Shift+Down. The selection is B2:C4 with row 3 hidden. Press **Ctrl+R**. Both visible pairs already agree.
3. Save as XLSX, reopen and clear the filter. C3 still shows 22 but **the line is gone**. Undo immediately after the fill restores it. Redo removes it again.
4. Repeat from the start with 29, 29, 29, 47 in E9:H9 and a second line in B3 for E9:G9. After clearing the filter, change L9 to 11. Save and reopen again.

| Selection in step 2 | Line in B3 | C3 after the edit | D1 |
|---|---|---|---:|
| B2:C2 and B4:C4 separately | Either | 29, 29, **11** | 46 |
| B2:C4 | No | Missing | 46 |
| B2:C4 | Yes | 29, 29, **47** | 46 |

In the last case C3 now reads `F9:H9`, the range from B3 moved right by one column. It looks correct until L9 changes. Both series lie below the list, so filtering the points themselves cannot explain this result.

## The count and the chart follow different row selections

The [recorded Fill Right cases](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L111) and [the command's own rule](../../../crates/calc-host/src/paste.rs#L755-L794) say to leave the filtered rows alone when some rows show. [Windows Excel set 37](../codex-answers.md#L144) confirms the repair for [sparklines](excel-questions/filter-line.md) too. The native case passed on `10abf90b0`.

Fill Right trims the selection to the first and last visible rows. It copies a **column** between them. [The sparkline copy](../../../crates/calc-host/src/copy_metadata.rs#L836-L846) receives the rows to skip only for a **one-row** source. That covers the repaired [single-cell Paste](filtered-rules.md) but misses this fill. [Both adding and removing lines](../../../crates/calc-host/src/sparklines.rs#L1516-L1563) use that empty exclusion list. The later checks [skip cell writes](../../../crates/calc-host/src/paste.rs#L830-L847) and [preserve notes, links and rules](../../../crates/calc-host/src/copy_metadata.rs#L354-L466) without restoring the charts. No [Skip blanks](skip-line.md) option is involved.

In four scratch files I exchanged just the data reference of one chart, in both directions for two different hidden rows. All four endpoints switched between 47 and 11 on reopening. The seven other endpoints, every destination count and the total of 70 in these larger examples stayed the same.

## What the models predicted

Reading the copy code suggested the gap. I gave [TLC](cases/FilterLine.tla) four rows, a fixed sequence of commands and two rules: apply the fill to the visible rows or to everything between the first and last. **TLC chose the visibility pattern and the edit before I ran the worksheet.** It did not discover the Rust code or choose the command order.

| Step in the counterexample | C2:C5 | Series in C3 |
|---|---|---|
| Show only rows 2 and 4 | 21, 22, 23, 24 | Original, ending at 47 |
| Fill B2:C5 right | 11, 22, 13, 24 | Copied, ending at 47 |
| Undo | 21, 22, 23, 24 | Original |
| Redo, reopen, clear filter | 11, 22, 13, 24 | Copied |
| Change L9 to 11 and reopen | 11, 22, 13, 24 | Still 47 instead of 11 |

The native replay covered 15 nonempty sets of visible rows, together or separately, four combinations of source and destination lines, and four choices of which original series to edit. On each of [e69fefc87](https://github.com/DnaCalc/DnaCalc/commit/e69fefc87edb27c031d8df55d40c812105ff43ee) and [isolated master 0ed078a29](https://github.com/DnaCalc/DnaCalc/commit/0ed078a29fc2a4199319a66cc44d5dbf0733a7f8), all 480 trials matched the interval model. **60 of 240 combined fills changed skipped charts.** In the final files, 24 lines disappeared, 24 appeared and 24 changed their source. Six of the redirected lines missed the edit. All 240 separate fills preserved the skipped charts. The 960 files per build include the intermediate saves.

### Two visible rows can cost every chart between them

[Lean](cases/FilterLine.lean) proves a consequence of the interval rule for any number of hidden rows between two visible ones. Put a chart only in each hidden C cell. A single fill reaches every chart. Split the selection anywhere between the visible endpoints and neither fill reaches any chart. If the visible numbers already agree, neither method changes a count.

Before trying the larger sheets, I used that prediction to choose 1, 2, 3, 5, 9, 16 and 32 hidden rows and every possible split. I tried equal and unequal counts on the hidden rows. On each build, **all 14 combined fills erased every line**, 136 in total. Undo restored them. All 150 split trials kept every line. The proof concerns the rule. These runs check it against Classic.

## Run the case and model

```sh
bash docs/reviews/codex/cases/filter-line.sh target/filter-line
lean docs/reviews/codex/cases/FilterLine.lean
mkdir -p target/filter-model
cp docs/reviews/codex/cases/FilterLine.{tla,cfg} target/filter-model/
(cd target/filter-model && tlc -workers 1 FilterLine.tla)
```

The [short case](cases/filter-line.sh) failed only the final comparison on both builds. It drives Classic's native page and workbook service on Linux. No physical keys, browser or live Excel. TLC reports `Trend` violated after reopening. Replace `Trend` with `Skipped` to see the immediate deletion. Set `RespectFilter = TRUE` and list `Numbers Shown Skipped Trend` to check the alternative. All four invariants and completion passed in 3,840 states.
