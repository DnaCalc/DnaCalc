# Goal Seek accepts 48 while the sheet still calculates 49

**Ask for four equal lengths totaling 48. Goal Seek accepts the request, but the total stays at 49.** Saving and reopening gives 49 again. Typing the very number Goal Seek tried gives 48.

## Two cells show the difference

1. Start with a blank workbook that has [Set precision as displayed](../../../crates/calc-doc/src/load/mod.rs#L1799-L1802) on. Enter `12.25` in A1 under General.
2. Give empty B1 the number format `0`. Copy B1 and use Paste Special → Formats on A1. Now enter `=A1*4` in B1. A1 shows 12 but still holds 12.25. B1 calculates 49.
3. Use Data → Goal Seek to set B1 to `48` by changing A1. The workbook accepts the command. A1 still holds 12.25, and B1 still gives 49. Both numbers go into the XLSX.

Instead of step 3, type `12.25` in A1 again. DNA Calc rounds the new entry to 12, and B1 gives 48. Pasting a format deliberately [leaves an existing number alone](../../../crates/calc-host/tests/round_trip.rs#L36461-L36466). The fault is the later success report. [A successful search must apply the solution](../../design/fast-calc/SPEC.md#73-the-end). If it cannot, it must say so.

## The trial rounds the number and the final edit skips it

Classic [sends the search as one edit](../../../apps/dna-kit/src/dialogs/goal_seek.rs#L104-L137) for this formula. It announces “Goal Seeking with Cell B1 found a solution.” on success. I tested [the workbook command behind OK](../../../crates/calc-skin-host/src/batch.rs#L2252-L2266), not the browser window.

The first trial [takes the stored 12.25](../../../crates/calc-host/src/goal_seek.rs#L82-L94). The engine [rounds a trial like a new entry](../../../crates/calc-engine/src/data_table/fast_calc.rs#L195-L212), so it uses 12 and gets 48. The [search stops there](../../../crates/calc-host/src/goal_seek.rs#L497-L507). The host [compares the unrounded trial with the original input](../../../crates/calc-host/src/goal_seek.rs#L297-L317). Both are 12.25, so it returns success with zero edits. The workbook revision stays the same. The separate search in turns also returns `Found`, input 12.25, result 48. Accepting that input skips the edit too.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh seek_length target/seek-length-review
```

The [two-cell case](cases/entry.rs#L2712-L2767) failed its final comparison on clean Linux x86-64 builds of `073e73bef` and `e1bc5019f09db6b4d8c5efc0301fab3626999609`. It requires a calculated result both immediately and after an XLSX round trip with a rebuild. The formula did not exist during Paste Formats, so [a stale reader](pasted-fill-result.md) cannot explain it.

On clean `073e73bef` I checked 80 workbooks, varying the sign, rounding direction, reopening before the search and both workbook commands. All 16 pasted-format cases and 16 [sheets copied from a full-precision workbook](../../../crates/calc-host/src/command.rs#L684-L697) kept the wrong total. All 48 controls worked: 16 searches at full precision changed the input and 32 with direct formatting or a fresh entry were already at the target. I checked both values, the formula, the precision setting and both formats directly in all 80 files. In 16 pairs only the two numbers differed from a workbook with a fresh entry.

In 16 more searches with zero or one decimal place, the host returned no edit after one trial. Eight used the fast calculation and eight [calculated in a copy of the sheet](../../../crates/calc-host/src/goal_seek.rs#L273-L297) because I added `+0*RAND()`. All 16 searches for the next whole step succeeded with one edit. No live Excel comparison.
