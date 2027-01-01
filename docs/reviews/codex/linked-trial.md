# A what-if table keeps 30 when its formula gives 58

**After an edit and Undo in Manual mode, Calculate can leave an independent column of a what-if data table one calculation behind.** Copy that result with Paste Values and the copy still says 30 after the original returns to 58. A second Calculate before copying avoids the error.

## The trial uses the same 11 as the formula

1. In a new worksheet enter 7, 11, 17 and 19 down A1:A4. Put `=A1+A3` in D1 and 5 in C2. Select C1:D2 and choose Data → What-If Analysis → Data Table. Use A1 as the column input cell. D2 gives 22.
2. Put `=D2+A2` in G1, `=A2+A4` in H1 and 11 in F2. Make F1:H2 another data table, with A2 as its column input cell. G2 gives 33, H1 and H2 both give 30.
3. Switch to Manual. Change A3 to 29, then Undo. Change A4 to 47 and choose Calculate Now once. D2 and G2 are back at 22 and 33. H1 gives **58**. H2 still gives **30**.
4. Copy H2, use Paste Values in J2, save and reopen. After a rebuild, H2 gives 58 and J2 still holds 30.

Skip only the change to A3 and its Undo. H1, H2 and the reopened J2 all give 58. The [table substitutes F2 for A2](../../../crates/calc-engine/src/data_table.rs#L1-L11). Both are 11. H1 reads only A2 and A4. The sole remaining change, A4, reaches H1 directly. Even if the other table were a calculation behind, nothing in H depends on it.

The [Windows Excel recording](../../../crates/calc-host/tests/fixtures/engine/cw-triallink-manual/excel.json) shows a delay when a change reaches a formula **only through another table**. The [repair](https://github.com/DnaCalc/DnaCalc/commit/50c689af1dd909dfe70aa7352a118e0d7489d790) covers that case. This finding concerns a separate, direct change. The recording does not establish Excel's answer for the [combined sequence](excel-questions/linked-trial.md).

## A previous edit can postpone the whole table

Likely cause: the engine decides [which tables to postpone for each edit](../../../crates/calc-engine/src/edit.rs#L957-L961). When the edit to A3 reaches G through D2, the decision [includes every result of that table](../../../crates/calc-engine/src/table_waits.rs#L206-L219), including H2. Further edits [add to the set](../../../crates/calc-engine/src/table_waits.rs#L86-L89). A direct change to A4 does not enter [the formula or trial cells themselves](../../../crates/calc-engine/src/table_waits.rs#L152-L161), so it does not override that earlier decision. At [the first calculation](../../../crates/calc-engine/src/table_waits.rs#L307-L317) the engine keeps the old result. Entering the two changed numbers together gives it both routes at once.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh linked_trial_after_undo target/linked-trial-review
```

The [test](cases/entry.rs#L2845-L2897) uses Classic's workbook commands and checks that the host reports [calculated numbers](cases/entry.rs#L714-L720). It passed on `e1bc5019f` before the change. On clean Linux x86-64 builds of `6ed568973` and master `4b7a232a756313d9a385518804771ca6dc0dbabb`, the two runs differed at H2 after Calculate and at J2 on reopening. No browser or live Excel run.

I tried 128 workbooks on each build. The earlier build gave 58 throughout. On each newer build, 20 copies kept 30. Calculating twice before copying gave 58 in all 128. Changing A3 back by hand instead of Undo had the same effect as Undo. So did leaving both edits in place, in either order. Pasting both together, using full calculation, replacing the link with equivalent arithmetic or adding `=D2+13` elsewhere avoided it. With one or three trial rows, before and after reopening, **only J2 differed** across all unpacked parts in each of the 20 comparisons with the corresponding direct edit or paste.
