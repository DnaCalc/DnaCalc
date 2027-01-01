# Select Current Array copies one count too few or one too many

**The same two counts, 13 and 20, can give a copy that totals 13, 33 or 130.** The formula always totals 33. Select Current Array can miss the second count or include an unrelated 97 below it. Reopening corrects the selection but leaves the pasted numbers in place.

## Two cells give different answers about their own range

Enter `=SEQUENCE(2)` in B2 of a blank sheet. From B2, Select Current Array (`Ctrl+/`) picks only B2. From B3 it picks B2:B3. A full calculation makes no difference. Save as XLSX and reopen. Both now pick B2:B3.

To see the effect on a copy, use Automatic calculation and a new sheet for each row below:

1. Put the starting number in A1, `=SEQUENCE(A1,1,13,7)` in B2, `=SUM(B2#)` in B1 and `=SUM(D2:D4)` in D1.
2. If indicated, save and reopen. If A1 is 3, change it to 2. Then enter 97 in B4. B2:B3 now hold 13 and 20. Both cells tell the grid that B2:B3 is the filled range. B1 gives 33.
3. Check Select Current Array from B3, then start again from B2. Copy the selection from B2 and use Paste Values at D2. Save, reopen and rebuild.

| A1 at entry | Reopen before the copy? | From B3 | From B2 | B1 | D1, live and reopened |
|---:|---|---|---|---:|---:|
| 2 | Yes | B2:B3 | B2:B3 | 33 | 33 |
| 2 | No | B2:B3 | **B2** | 33 | **13** |
| 3 | Yes | **B2:B4** | **B2:B4** | 33 | **130** |

In the last sheet even asking from the unrelated 97 selects B2:B4. After reopening, asking from 97 gives “No cells were found.” Without the copy, the two sheets that started from a saved file produced identical unpacked files after the final save.

## The command uses the original range before checking the current result

[Ctrl+/](../../../apps/dna-grid/src/lib.rs#L1327) and [Go To Special](../../../apps/dna-kit/src/dialogs/go_to.rs#L317) ask for [Current Array](../../../apps/dna-skin-runtime/src/edits.rs#L118). Classic [selects the returned areas](../../../apps/dna-kit/src/session.rs#L1555-L1569) and [copies that range](../../../apps/dna-kit/src/paste_special.rs#L291-L310). The [workbook query](../../../crates/calc-skin-host/src/special_cells.rs#L212) calls [current_array](../../../crates/calc-host/src/special_cells.rs#L452-L458), which returns the [array definition](../../../crates/calc-doc-model/src/definitions.rs#L1584-L1590) whenever it covers the active cell. A [new dynamic formula](../../../crates/calc-host/src/command.rs#L193-L196) can have just its first cell in that definition. An opened one can cover cells its result has since left.

Only a cell outside that definition reaches the [current spill lookup](../../../crates/calc-host/src/state.rs#L1714-L1722). That explains why B3 works on entry and why B4 still counts after the result shrinks. The live range itself is right, unlike the [earlier saved range case](saved-spill-range.md). These sheets need neither Manual calculation nor Undo. Fixed arrays have a declared extent and are outside this finding.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh current_array_counts target/current-array-review
```

The [case](cases/entry.rs#L3172-L3220) uses Classic's workbook queries, Copy and Paste Values. It checks the filled range and compares calculated totals before and after reopening. Only the final comparison between histories fails. Reproduced on clean isolated builds of `a9c41e37c`, `2685f8170`, `46ebe8ab0` and master `60257dfb0e37198e07772383525fb6a2a08279c1`, Linux x86-64. No browser, physical key or live Excel run.

On `a9c41e37c` I paired 168 selections with 168 direct copies of the live range. I varied rows and columns, the active cell, growth, shrinkage, unchanged size, prior reopening, a neighboring count and Automatic or Manual with Calculate. I also checked Undo, Redo, full calculation and reopening. **84 selections were wrong**, each matching the original definition. In 44 the copy missed counts, in 20 it included 97 and in 20 it included only extra blanks. All 168 direct copies gave the right total. In the 336 XLSX files, 104 pairs matched part for part. In the other 64 only the pasted cells and their total differed. All 336 files matched the repeat on `46ebe8ab0` part for part.
