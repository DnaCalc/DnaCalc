# Paste and Fill Down overwrite filtered counts from a fixed array

**One paste changes B4 and leaves C4 alone on the same hidden row.** B2 and C2 both contain `=$D$2`. The only difference is that B2 was entered with Ctrl+Shift+Enter, making it a fixed array formula. Ordinary Paste and Fill Down both replace B4's number with that formula. Pasting into the two visible rows separately kept the hidden number.

I reproduced this in native Classic on clean Linux builds of 31541a0e6 and a9eceaee9. The counts below are per build. All 774 saved workbook pairs matched across builds, part for part. I did not run a browser or live Excel.

## The hidden change survives reopening

1. Enter `Site`, `First`, `Second` in A1:C1. Put Lake, Lake, Grove and Lake in A2:A5. Put 11 in D2. Enter `=$D$2` in B2 with **Ctrl+Shift+Enter**, then in C2 with **Enter**. Put the number 11 in all six cells of B3:C5. In E1 and F1 sum B3:B5 and C3:C5 respectively.
2. Filter A1:C5 to Lake. Row 4 disappears. Copy B2:C2. From B3 press Shift+Right and then Shift+Down once. Check the selection is B3:C5. Paste with Ctrl+V.
3. Undo, redo, save as XLSX, reopen and clear the filter. Both totals are 33. **B4 contains `=$D$2`; C4 contains the number 11.** Change D2 to 47, save and reopen.

| Command on a fresh copy | B3, B4, B5 | C3, C4, C5 | E1 and F1 |
|---|---|---|---|
| Paste once | 47, **47**, 47 | 47, 11, 47 | **141** and 105 |
| Fill Down on B2:C5 | 47, **47**, 47 | 47, 11, 47 | **141** and 105 |
| Paste separately into B3:C3 and B5:C5 | 47, 11, 47 | 47, 11, 47 | 105 and 105 |
| Enter both formulas normally, then Paste or Fill Down | 47, 11, 47 | 47, 11, 47 | 105 and 105 |

In the first two files before changing D2, the **only difference** from the separate pastes across all uncompressed parts was `<f t="array" ref="B4">$D$2</f>` in B4. Undo restored the original inputs. Redo restored the extra formula.

One column suffices. In two pairs of starting files I changed only B2's formula tag between `<f>` and `<f t="array" ref="B2">`. With a fixed array both commands replaced a hidden 29 with 11 immediately. With a hidden 11 only the later edit exposed the change to 47. All eight ordinary-formula or separate-paste controls kept the original number.

## Only the array edit survives the row check

[Windows set 36](../codex-answers.md#L138) distinguishes ordinary Paste from Paste Special. Ordinary Paste leaves out filtered rows. [Fill Down over several rows](../codex-answers.md#L69) leaves them out too. These recordings do not settle the exact [mixed array case](excel-questions/filtered-rules.md#does-a-fixed-array-change-which-rows-get-a-formula). The discrepancy here is within a single DNA Calc command. No Paste Special choice is involved.

For a [one-row copy](../../../crates/calc-host/src/paste.rs#L807-L811), the planner [removes edits on hidden rows](../../../crates/calc-host/src/paste.rs#L1092-L1096). [Fill Down](../../../crates/calc-host/src/paste.rs#L777-L790) uses the same check after copying a fixed array. [Copy](../../../crates/calc-host/src/copy.rs#L2506-L2535) writes a fixed array with `SetArray`. [The row check](../../../crates/calc-host/src/paste.rs#L834-L852) removes `Set` and `SetFormat` and splits `Clear`, but passes `SetArray` through. That explains why moving the fixed entry to C2 moves the loss to C4. Check [copies of part of an array](../../../crates/calc-host/src/copy.rs#L2536-L2563) too. Do not split a multirow array into independent cells.

## TLC predicted two different failures

Reading the row check suggested the missing case. I gave [TLC](cases/FixedRows.tla) the two possible rules and asked whether both columns keep the same rows. TLC searched the model, not the program. Before running Classic it found:

- `Late`: with only the middle destination hidden and all counts at 11, the first visible disagreement in the numbers comes after changing D2. This is the example above.
- `Balanced`: start both columns at 29, 11, 65. Show only the middle destination and select the full rectangle explicitly. Paste once. After changing D2, the left column shows 47, 47, 47 and the right 29, 47, 65. **Both total 141**, despite two wrong counts.

With the same hidden-row check for fixed and ordinary formulas, all five invariants and completion passed in 2,205 model states. In Classic I tried the seven nonempty visibility patterns, three starting lists and five source arrangements: neither cell fixed, either one fixed, both fixed separately or one two-cell array. Fill Down stops at the last visible row. Paste uses the full rectangle.

| Method | Trials | Trials changing hidden cells | Hidden cells replaced | Trials with no immediate number change among those affected |
|---|---:|---:|---:|---:|
| Paste | 105 | 72 | 162 | 28 |
| Fill Down | 105 | 48 | 90 | 20 |
| Paste visible rows separately | 105 | 0 | 0 | 0 |

All 315 trials matched the model of the current rule. I checked 390 Undo and Redo pairs, then 3,780 destinations, 1,500 fixed ranges and 1,260 totals across 630 files. A single two-cell array can overwrite **both** hidden counts, so comparing the two columns alone would miss it.

## The last paste can decide every site's count

[Lean](cases/FixedRows.lean) checks a consequence for two complementary filters. With both formulas ordinary, the two pastes commute: each site gets its own source. If the fixed formula reaches every row, the last source supplies the entire first column. An edit can then move the two totals the same distance in opposite directions.

I alternated Lake and Grove, with a separate source for each outside the filter. Both started at 11. I pasted each source over the full rectangle with only its site showing, removed the filter, reopened and changed Lake to 47. With 32 rows of each site, the intended total is **1,856**. Lake last gave **3,008**. Grove last gave **704**. The ordinary column gave 1,856 both ways.

All 24 mixed trials gave the predicted wrong total. All 24 controls with ordinary formulas passed. I used 1, 2, 3, 7, 16 and 32 pairs, both orders, with and without reopening between pastes. The 120 files confirmed 4,880 destination cells and 240 totals, including 244 references to the wrong site in the final files.

## Run the short case and model

```sh
cases=docs/reviews/codex/cases
bash "$cases/filtered-rules.sh" target/fixed-rows fixed
lean "$cases/FixedRows.lean"
mkdir -p target/fixed-model
cp "$cases"/FixedRows.{tla,cfg} target/fixed-model/
(cd target/fixed-model && tlc -workers 1 FixedRows.tla)
```

The [Classic case](cases/filtered-rules.sh#L229-L342) fails only its last comparison, for Paste and Fill Down with a fixed B2. TLC stops at `Late`. Replace `Late` with `Balanced` in the copied configuration for the second trace. Set `KeepArrayEdits = FALSE` and `INVARIANTS Undo Visible Hidden Late Balanced` to check the alternative.
