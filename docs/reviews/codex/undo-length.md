# Undo changes a length from 12.25 to 12

**Clear a cell and undo the clear. The cell looks the same as before, but four lengths now total 48 instead of 49.** DNA Calc saves the shorter length. Undoing a deletion of the entire column restores the original number.

## The format hides what Undo lost

1. In a workbook that already has Set precision as displayed on, enter `12.25` in A1 under General. Format empty B1 as `0`. Copy B1 and use Paste Special → Formats on A1.
2. Enter `=A1*4` in B1. A1 shows 12, but B1 calculates 49. A save at this point records 12.25 and 49. You can reopen that file before continuing.
3. Clear Contents on A1. B1 gives 0. Choose Undo once. A1 shows 12 again, but B1 now gives 48. Rebuilding or reopening does not bring back 49.

Undo should put back the pre-clear input, 12.25. The [recorded format behavior](../../../crates/calc-host/tests/round_trip.rs#L36461-L36466) deliberately distinguishes pasting the format from applying it directly. No setting or format changed between the clear and Undo. The [permanent rounding when switching the setting on](../../../crates/calc-host/src/session.rs#L3010-L3035) happened before there were any numbers. This case needs no [Goal Seek](seek-length.md).

## Restoring a cell treats the old input as a new entry

History [copies the prior input](../../../crates/calc-host/src/history.rs#L578-L583) into [an edit to put it back](../../../crates/calc-host/src/history.rs#L615-L619). Undo [replays that edit](../../../crates/calc-host/src/session.rs#L5080-L5095) through [the usual command path](../../../crates/calc-host/src/session.rs#L4829-L4836). That path [rounds a number using the cell's format](../../../crates/calc-host/src/command.rs#L853-L865) even while replaying history. Deleting a column instead [keeps the whole prior worksheet model](../../../crates/calc-host/src/history.rs#L524-L552), which [comes back unchanged](../../../crates/calc-host/src/session.rs#L5193-L5205) when the setting has not been turned on since the edit.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh undo_length target/undo-length-review
```

The [setup](cases/entry.rs#L2712-L2747) and [test](cases/entry.rs#L2769-L2797) use Classic's workbook commands on Linux x86-64. On clean builds of `e1bc5019f` and `03e37729757a2e695cb038abdad1256a32ee4222` the column control gave 49 before and after reopening. The cell case gave 48 both times. No browser or live Excel comparison.

In 160 trials on `073e73bef`, I varied the sign, rounding direction and reopening before the edit. All 24 cases with a pasted integer format, displayed precision and Clear Contents, Clear All or a replacement number lost the fraction. Redo followed by another Undo lost it again. Changing the neighboring cell or deleting the column worked, as did all controls under full precision, General or a directly applied format. I checked 480 XLSX files. In all 48 comparisons that failed, the only changes from the original across the unpacked files were the input and the formula's saved result.
