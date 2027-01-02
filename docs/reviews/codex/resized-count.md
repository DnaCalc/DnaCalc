# Widening a table and shrinking it back loses a count

**An existing total changes from 11 to 29 and then to zero.** The column it read never left the table. A space before the closing bracket makes the difference. DNA Calc also saves the broken formula as the rule for new rows. After reopening, entering 47 in a new row gives zero instead of 94 in the column beside it.

## Two orders give different results

1. Enter `Count` in A1, `Other` in B1, 11 in A2 and 29 in B2. Make **only A1:A2** a table with headers named `Birds`.
2. Enter `=IFERROR(SUM(Birds[Count ]),0)` in F1. There is one ordinary space between `t` and `]`. Enter `=SUM(Birds[Count])` in F2. Both give 11.
3. Change B1 to `Count` followed by one space. Use Resize Table to extend `Birds` to A1:B2. In a second workbook do these two actions in the opposite order.
4. Resize both tables back to A1:A2. Undo and redo that resize. Change A2 to 47, calculate in full, save and reopen.

| Stage | F1: heading first | F1: resize first | F2 in both |
|---|---:|---:|---:|
| Before either action | 11 | 11 | 11 |
| Both columns in the table, both headings set | **29** | 11 | 11 |
| Back to A1:A2 | **0** | 11 | 11 |
| Undo | **29** | 11 | 11 |
| Redo | **0** | 11 | 11 |
| Edit, calculate and reopen | **0** | 47 | 47 |

With the heading first, F1 keeps `[Count ]` when B joins. When B leaves, F1 becomes `=IFERROR(SUM(#REF!),0)`. In the other order DNA Calc changes the reference to `[Count]` when B gets its name. **Using the exact original heading in the formula from the start preserved 11 and then 47.** Do not strip spaces from all headings: two fields can differ by just that space.

This comparison uses DNA Calc's own [rule for preserving a reference on rename](../../../crates/calc-host/tests/round_trip.rs#L25553-L25612). The original field keeps ID 1, and B gets ID 2. The formula was entered when there was only one field and nobody edited it afterward. [Whether Excel accepts or normalizes the extra space on entry](excel-questions/resized-count.md) is still open.

## New rows inherit the error

Use A1:C1 headings `Count`, `Double` and `Count` followed by a space. Put 11 in A2 and 29 in C2. Make A1:B2 a table named `Birds`. Enter `=IFERROR(Birds[[#This Row],[Count ]]*2,0)` in B2. It gives 22. Widen to A1:C2 and it gives 58. Shrink back and it gives zero. Save and reopen before entering 47 in A3.

The file holds `IFERROR(#REF!*2,0)` in the table's `calculatedColumnFormula` and in B2 and B3. The total of `Double` reopens as **0 instead of 116**. With `[Count]` the two results are 22 and 94. Of 16 trials per build, all six with an extra leading space, trailing space or both and the matching heading set first lost the rule. The other ten kept it. Reopening between steps made no difference.

## TLC found the first switch in two steps

The [TLA+ model](cases/ResizeCount.tla) checks that the result keeps following A2. TLC found `H` (type the heading) then `G` (grow), giving 11, 11, 29. Checking just whether the reference survives gave `H`, `G`, `S` (shrink). With both inputs initially 11 that trace gives **11, 11, 11, 0**. Equal counts hide the switch until the field leaves.

I replayed all 480 complete histories on `a419f79f4`, `6c414addf` and `a3299b030`. I tried both starting counts for B2 and every order of the three actions, editing A2 to 47, editing B2 to 53 and saving and reopening. Shrink follows both heading and growth. Each edit included Undo and Redo. Each history ended with full calculation and a separate check of the last save after reopening.

* Per build, all 36,480 calculated readings across 9,120 states matched the model and the controls. All 240 heading-first histories lost the reference, 36 with no visible change on growth. All 240 growth-first histories preserved it. The explicit `#Data` form behaved like the short form. The exact heading and a direct reference always followed A2.
* Checked 4,620 field identities, 6,720 inputs and 13,440 formulas and results in 3,360 files per build. Of those results, 756 read a different count and 840 hid `#REF!` as zero. The files matched part for part across all three builds.
* In four copies saved just after the two actions, I changed only the space in F1's formula and left the saved values alone. Rebuilding, changing B2, shrinking and changing A2 reversed the final outcome in F1 in all four copies. The other three formulas kept their outcomes.

## Why the order matters

[Lookup](../../../crates/calc-fml/src/reference/structured.rs#L94-L104) tries the exact text, then the text with outer spaces removed. [Editing a heading](../../../crates/calc-host/src/tables.rs#L2948-L2958) checks [which column the same spelling would find afterward](../../../crates/calc-fml/src/reference/structured.rs#L451-L477). It writes the original heading if the answer would change.

[Resize](../../../crates/calc-host/src/tables.rs#L1815-L1845) builds its list from old fields that changed name or left. Adding B leaves that list empty. The unchanged spelling now finds B exactly. Removing B puts its name on the list and [replaces that reference with `#REF!`](../../../crates/calc-fml/src/reference/structured.rs#L272-L296), including in the [saved column rule](../../../crates/calc-host/src/tables.rs#L1035-L1052). This differs from the repaired [SUBTOTAL case](subtotal-space.md), which involved an internal space and creating a totals row.

In the model only, preserving the original field when the new heading would take its place passed both invariants and completion in 1,424 states. The original model also finished in all 1,424 states. That checks these finite histories, not general workbook progress.

## Run the cases

The [total](cases/entry.rs#L4558-L4605) and [calculated column](cases/entry.rs#L4607-L4646) failed only their last comparisons on clean isolated master `a68c978cf6c9e7080e8e8c7739b3364cc47e41e3`. The libraries came from a fresh build of `eeed090fc7941d768c0d18a8f224c26cf52869f7`. Only benchmarks and tracker records changed after that. Both cases also failed on `6c414addf` and `a419f79f4`. Native Linux workbook commands. No browser or live Excel.

```sh
bash docs/reviews/codex/cases/entry.sh resize_count target/resize-count
target/resize-count/entry --exact resize_count_column --nocapture
```

With TLC on the path, the [default configuration](cases/ResizeCount.cfg) should fail `FollowsCount`. Replace `FollowsCount` with `Survives` for the three-step trace. To check the alternative, set `KeepOnGrow = TRUE` and include both invariants.

```sh
mkdir -p target/resize-model
cp docs/reviews/codex/cases/ResizeCount.{cfg,tla} target/resize-model/
(cd target/resize-model && tlc -workers 1 ResizeCount.tla)
```
