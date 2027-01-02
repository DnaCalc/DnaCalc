# To table changes which cells a card reads

**The Board shows 36, but its copy in the worksheet saves 32.** A formula on each card adds the same adjustment from `$F$1`. After **To table**, only the first row still uses F1. The second reads F2 and the third reads F3. Even the first row can lose the adjustment if inserting the column moves the input.

## One edit separates two identical figures

1. Put **3** in each of F1, F2 and F3. Make A7:C10 a table named `Tags`. Use these rows:

   | Tag | Stage | Birds |
   |---|---|---:|
   | Finch | Seen | 11 |
   | Owl | New | 29 |
   | Gull | Seen | 47 |

2. On the Board for `Tags`, under **Figures → On each card**, add `=[@Birds]+$F$1` twice. Call one `Adjusted` and the other `Check`. Both show **14, 32, 50**. Press **To table** beside `Adjusted`. D8:D10 still show the same numbers.
3. Change F1 to **7**. `Check` shows **18, 36, 54**. The new column shows **18, 32, 50**. Undo restores agreement. Redo, save as XLSX, reopen and calculate fully. The difference remains.
4. In another copy start again and change only **F2** to 7. `Check` stays at **14, 32, 50**. The new column gives **14, 36, 50**. Neither original formula referred to F2. With `=[@Birds]+3` instead, both stay at 14, 32, 50.

The second figure is a control. One figure alone gives the same worksheet failure. The [Board guide](../../user/board.md#L115-L137) describes `[@Birds]` as the part that changes with the card. It says **To table** puts that formula in the worksheet. This test uses DNA Calc's own two readings of one formula. It makes no claim about a Board command in Excel.

## An input beside the table can disappear from every result

Repeat with the table in **A1:C4** and leave E1:E3 empty. The new column shifts F1:F3 to **G1:G3**. D2:D4 still read F1:F3, now empty, giving **11, 29, 47** immediately. Changing G1 to 7 leaves those numbers untouched. The two card figures both follow G1 and show **18, 36, 54**. Here even `Adjusted` remains on the Board alongside the new column.

In a workbook that already has the new column, check the references in **every row**. Use the current position of the input, including the shift if there was one. Typing dollar signs in the Board formula before conversion did not protect the reference.

## What the model caught and what it missed

I started with a property: translating a card formula into a worksheet column must preserve its values through later edits. I tested the property against an ordinary fill down, in which a relative row can move. With all three inputs equal, TLC picked **convert, reopen, change F2**. That trace made a difference visible without ever changing the shared input. The initial model still protected `$F$1`.

The **first native run** stopped because F1 was missing. Looking at the cells showed the input had moved to G1. This was outside that first model. Reading the reference writer also suggested that even `$F$1` would become relative. I extended [the model](cases/CardColumn.tla) to distinguish these cases before replaying the full set. TLC rejected the fixed-reference check with 3, 3, 5 in F1:F3. The last result became 52 instead of 50. Leaving the input above the table isolated the fill from the shift.

For each placement I tried four spellings of F1, all eight triples of 3 and 5 and six orders for editing two distinct inputs. Each trial checked the original cards, conversion, reopening, an edit to 7, Undo, Redo, another edit to 13 and reopening again. With the inputs above the table **144 of 192** conversions differed immediately. Of the 48 that looked right, changing F1 missed two rows in 16 and changing an unrelated cell changed a result in 32. Keeping the shared input in the model passed all checks in 1,536 states per placement.

With the inputs beside the table, **all 192** conversions differed immediately. Across both placements on Linux master `92c2d5a0f`, the original 1,152 card readings agreed with the shared input. All 8,064 calculated worksheet readings matched the extended model, including the wrong results. I checked 2,304 inputs and 2,304 formulas with their results in the XML of 768 saved files. **1,728 saved results** differed from the value the original figure would give.

## The Board stores a location, then the worksheet fills down

The [figure editor](../../../apps/dna-view-board/src/figures.rs#L651-L660) separates cell references. The [address writer](../../../apps/dna-view-board/src/figures.rs#L144-L197) renders an ordinary cell as `Sheet1!F1`, even for `$F$1`. This works while [the Board](../../../apps/dna-view-board/src/figures.rs#L395-L427) evaluates one expression across the cards. [To table](../../../apps/dna-view-board/src/figures.rs#L740-L753) takes that text **before** the [column writer](../../../apps/dna-view-board/src/edits.rs#L122-L142) inserts the column, enters the formula and fills down. The file contains `Tags[[#This Row],[Birds]]+Sheet1!F2` on the second row. Recalculation faithfully uses the wrong input.

Resolve the figure's references after the insertion and keep ordinary shared inputs fixed when writing the column. Keep `[@Birds]` specific to each record. Check the removal of the converted figure too: the code compares it with the copy taken before the move. This is separate from [the criteria in the offered figures](card-tags.md). There is only one table here.

## Run the checks

The [native case](cases/card-column.rs) drives the Board and its To table handler against the real workbook service. On clean Linux master `d7d1814c2` the constant control passed. The three `$F$1` cases failed the final comparison, including after a full calculation on reopening. From the repository root:

```sh
bash docs/reviews/codex/cases/board.sh column target/card-column
```

For [TLC 2.19](README.md#calculation-progress-and-parallel-results), set `TLA2TOOLS_JAR` to the absolute jar path. Each of the first three checks should fail. The last two runs keep the reference and should pass. In the model, `fixed` is 0 through 3 for `F1`, `$F1`, `F$1` and `$F$1`. Target 0 is an empty cell. `Fill` keeps explicit row locks, `Retype` drops them, and `Keep` follows the shared input.

```sh
mkdir -p target/column-trace
cp docs/reviews/codex/cases/CardColumn.{tla,cfg} target/column-trace/
cd target/column-trace
for check in Same Untouched Pinned; do
    sed "s/^INVARIANTS .*/INVARIANT $check/" CardColumn.cfg > "$check.cfg"
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config "$check.cfg" CardColumn.tla
done
for shift in FALSE TRUE; do
    sed -e 's/Retype/Keep/' -e "s/Shift = FALSE/Shift = $shift/" CardColumn.cfg > Keep.cfg
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config Keep.cfg CardColumn.tla
done
```
