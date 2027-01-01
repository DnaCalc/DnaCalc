# A what-if table keeps 30 when its formula gives 58

**Repaired for [names](https://github.com/DnaCalc/DnaCalc/commit/19a9f2394aaf637b15cd93aec986d7f4d7a8116c) and [cells](https://github.com/DnaCalc/DnaCalc/commit/f580643ebf865068d6eea6a7ed7e1891b1838888).** H2 now gives 58 on the first calculation in both edit orders, as [Windows Excel does](excel-questions/linked-trial.md#what-if-the-direct-change-is-to-a-name). The adjacent G2 can still differ intentionally. When A3 changes first, Excel shows the old 33 once. DNA Calc shows 45 at once. The failures below describe the earlier builds.

## Changing a name still saves 30

1. Define the workbook name `Birds` as `=19`. Set up the two tables in steps 1 and 2 [below](#the-trial-uses-the-same-11-as-the-formula), with `=A2+Birds` in H1. H1 and H2 both give 30.
2. Switch to Manual. Change A3 to 29. In Name Manager change `Birds` to `=47`. Choose Calculate Now once. H1 gives **58**, H2 gives **30**. Undoing the A3 edit before changing the name gives the same wrong pair. Skipping the A3 edit gives 58 in both cells.
3. Copy H2 and paste just the value in J2. Save and reopen. After a rebuild H2 gives 58 and J2 still holds 30. H2 substitutes 11 for 11 in a formula that never reads the first table. No change to A3 can explain the difference.

Run `bash docs/reviews/codex/cases/entry.sh linked_trial_name target/linked-trial-review` for [both edit orders, Undo and the name alone](cases/entry.rs#L2845-L2897) using [Name Manager's edit](../../../apps/dna-kit/src/name_manager.rs#L189-L197). Both orders and Undo saved 30. The name alone saved 58. The original `linked_trial_after_undo` saved 58 all four ways. Checked clean Linux builds of `17a5592bf` and `0e06372fdf2acfa98aaf324fa9819746ed9ef5f9` and repeated on `51c463445`, which changed benchmarks only. On `30626b03a` both cases saved 58 all four ways. The Excel recordings do not use Undo.

In 128 trials per build, **28 copies kept the old number**. Sixteen kept 30 instead of 58. Twelve kept 52 instead of 80 or 92 with `=D2+A2+Birds` as the only formula of the second table. Both workbook and sheet names failed, whether the name held a number or referred to a cell. Editing the cell itself worked. In each affected file only J2 differed from the control with the same inputs and either no prior edit or a full calculation. The results also reproduced on `87a815143`, before the [latest timing change](https://github.com/DnaCalc/DnaCalc/commit/f6aea2af43b23cde811d67cae1c88b1f4a246ce3).

## A name edit can hide a later cell edit

Use `=A2+A4+Birds` in H1 with A4 initially 0 and `Birds` initially 19. Change A3 to 29, A4 to 13 and `Birds` to 47, in any order. H1 gives 71. Of the six orders, the three that change the name before A4 leave **30** in H2 on the first Calculate. The other three give **71**. Even changing the name back to 19 before editing A3 and A4 leaves 30 instead of 43.

The engine [collects a name's readers](../../../crates/calc-engine/src/edit.rs#L829-L842) but [skips the test for a direct route](../../../crates/calc-engine/src/edit.rs#L930-L962) on that edit. It also [drops H1's input links](../../../crates/calc-engine/src/state.rs#L2747-L2772) until calculation binds H1 again. In the workbook's dependency view, A4 stopped listing H1 immediately after the name change. D2 kept G1. This explains why [the table can stay on the waiting list](../../../crates/calc-engine/src/table_waits.rs#L94-L107) even when A4 changes next. [Calculate keeps its old result once](../../../crates/calc-engine/src/table_waits.rs#L328-L339).

The [TLA+ model](cases/TrialDelay.tla) first found a two-edit counterexample: change A3 and then `Birds`. The first version missed three of 39 sequences of one to three edits. Accounting for H1's missing links predicted all eight failures, then all 26 more in 81 new sequences of four edits. All 120 second calculations agreed. The model concerns this particular pair of tables in Manual, not parallel execution or Excel's behavior.

Run TLC with Bash from the repository root. The first run should report `Invariant First is violated`. The second checks the alternative of counting the name change as a direct change here. All 361 states passed with that rule. It is a model comparison, not a product repair.

```bash
mkdir -p target/trial-delay
cp docs/reviews/codex/cases/TrialDelay.{cfg,tla} target/trial-delay/
cd target/trial-delay
jar=${TLA2TOOLS_JAR:-/usr/local/share/tla2tools.jar}
java -cp "$jar" tlc2.TLC -workers 1 TrialDelay.tla
sed 's/RegisterNames = FALSE/RegisterNames = TRUE/' TrialDelay.cfg > Direct.cfg
java -cp "$jar" tlc2.TLC -workers 1 -config Direct.cfg TrialDelay.tla
```

## The trial uses the same 11 as the formula

This original **cell edit** failed before the repair. All 128 cell-edit trials passed on `17a5592bf`.

1. In a new worksheet enter 7, 11, 17 and 19 down A1:A4. Put `=A1+A3` in D1 and 5 in C2. Select C1:D2 and choose Data → What-If Analysis → Data Table. Use A1 as the column input cell. D2 gives 22.
2. Put `=D2+A2` in G1, `=A2+A4` in H1 and 11 in F2. Make F1:H2 another data table, with A2 as its column input cell. G2 gives 33, H1 and H2 both give 30.
3. Switch to Manual. Change A3 to 29, then Undo. Change A4 to 47 and choose Calculate Now once. D2 and G2 are back at 22 and 33. H1 gives **58**. H2 still gives **30**.
4. Copy H2, use Paste Values in J2, save and reopen. After a rebuild, H2 gives 58 and J2 still holds 30.

Skip only the change to A3 and its Undo. H1, H2 and the reopened J2 all give 58. The [table substitutes F2 for A2](../../../crates/calc-engine/src/data_table.rs#L1-L11). Both are 11. H1 reads only A2 and A4. The sole remaining change, A4, reaches H1 directly. Even if the other table were a calculation behind, nothing in H depends on it.

The [Windows Excel recording](../../../crates/calc-host/tests/fixtures/engine/cw-triallink-manual/excel.json) shows a delay when a change reaches a formula **only through another table**. The [repair](https://github.com/DnaCalc/DnaCalc/commit/50c689af1dd909dfe70aa7352a118e0d7489d790) covers that case. This finding concerns a separate, direct change. The recording does not establish Excel's answer for the [combined sequence](excel-questions/linked-trial.md).

## Run the original case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh linked_trial_after_undo target/linked-trial-review
```

The [test](cases/entry.rs#L2845-L2897) uses Classic's workbook commands and checks that the host reports [calculated numbers](cases/entry.rs#L714-L720). It passed on `e1bc5019f` before the change. On clean Linux x86-64 builds of `6ed568973` and master `4b7a232a756313d9a385518804771ca6dc0dbabb`, the two runs differed at H2 after Calculate and at J2 on reopening. No browser or live Excel run.

I tried 128 workbooks on each build. The earlier build gave 58 throughout. On each newer build, 20 copies kept 30. Calculating twice before copying gave 58 in all 128. Changing A3 back by hand instead of Undo had the same effect as Undo. So did leaving both edits in place, in either order. Pasting both together, using full calculation, replacing the link with equivalent arithmetic or adding `=D2+13` elsewhere avoided it. With one or three trial rows, before and after reopening, **only J2 differed** across all unpacked parts in each of the 20 comparisons with the corresponding direct edit or paste.
