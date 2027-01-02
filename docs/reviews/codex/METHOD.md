# How to catch a difference that two paths share

## Start with a property as well as a suspected fault

Keep reading code and trying worksheets. For a separate search, write down what must stay true **before** choosing a faulty implementation. Say which first exposed a failure: code inspection, a worksheet run or a model. A later model that explains an example does not get credit for finding it. If the model generated the commands but only DNA Calc gave the wrong answer, say so.

The [first property](cases/Revisions.tla) asks whether the latest inputs still determine every current answer after edits, Undo, Redo, calculation, cancellation and Save Copy in Automatic. Two sites start with 11 birds each. A reference to the wrong site can look right until one count changes.

**Example from a deliberately broken model.** I allowed Save Copy to write an unfinished calculation's result. TLC chose `S T R W`: switch to the second site, start calculating 11, change that count to 47 and save a copy. TLC reported `Snapshot` violated: the file held 11 where it could hold 47 or no result. The [driver](cases/handoff.sh) keeps that trace in `cache.log`. DNA Calc passed this test.

- Let TLC enumerate valid histories, including returns to identical inputs through different edits. Check the model with deliberate mistakes. A counterexample to a deliberate mistake tests the rule, not DNA Calc.
- [Replay the commands](cases/handoff/revisions.rs) on real workbooks. Check the inputs at each step, compare current results with fresh single-thread calculations and check the saved values before rebuilding. Check completion before forcing another calculation. Record actual interruptions and worker use separately.
- Check that the test can fail. In a separate scratch workbook I made only C17 read the first site throughout. C17 doubles the selected count and adds 17. The replay caught 39 instead of 111 on the third command, before Save. The original sheet, model and reference calculation were unchanged.

For each disagreement, shorten the sequence, check the contract and try another independent observation. Record which property failed or which assumption was wrong. [Lean](cases/Revisions.lean) covers any finite ordering of correct replies to immutable revisions. Neither that proof nor a passing bounded search establishes how Rust schedules those replies.

## Fifth look back, 2027-01-02 00:36 UTC

**Keep reopening before a command that reads saved settings.** In the January 1 rounds at 09:49, 10:19 and 10:49, the extra 376 runs took 16.84 seconds, against 12.83 for the originals, excluding common setup. Reopening only at the end missed [32 changed subtotals and 32 extra refusals](saved-filter-range.md). The appended subtotal trials added nothing. The [comma in a custom list](saved-site-order.md) also changed the order, but Windows Excel did the same. That leaves one confirmed fault in three groups.

**Check what finished, not just whether work stopped.** The [eight rounds from 20:19 through 23:49](STATE.md#resume-here) took 159 minutes 40 seconds from scheduled starts to checkpoints, including builds and counting the combined 21:49 and 22:19 work once. They found four new faults: [unequal calculation counts](calculate-both-copies.md), [a skipped workbook](calculate-other-sheet.md), [arguments saved as text](previewed-argument.md) and [a substituted name](selected-name.md). They also extended the [linked table case](linked-trial.md#changing-a-name-still-saves-30). The first and the linked table now pass the repair checks. In the second, calculation reaches idle but a sum stays at 40 instead of 52.

**Check old charts as well as new ones.** The repair for a [new chart](saved-chart-counts.md) passed. A [reopened chart](shortened-chart-counts.md) kept both old points after the list shrank. In a scratch copy I changed just the first saved 11 to 12 in memory. The XML check rejected the change. All 480 unaltered files matched the predictions, including the stale series.

**Next trial.** After reopening, change an input and put its opening value back. Compare saving then with saving after also changing an unrelated cell. In the chart trials the first path could keep the entire file unchanged. Try three other groups, measure the extra time and retain the comparison only if it exposes a fault or rules out a false alarm missed by a single save.

## Fourth look back, 2027-01-01 09:48 UTC

**Compare the choices with what the sheet actually shows.** In [13 rounds on December 31](STATE.md#resume-here), 00:49 through 06:49, the 32 minutes on sparklines and filter choices found three faults. The other 90 active minutes found no separate fault but extended the recorded spill, iteration and SCAN differences. All six reports have repairs that passed their independent examples today. The new register also answered two open questions: a hidden total follows a moved input and the last fraction of a second can belong to tomorrow. The first check initially looked in A6 for the comparison formula. Showing totals now pushes it to A7. The saved formula and its result confirmed the move.

**Drop routine reversal of unrelated edits.** In 14 minutes on SEQUENCE, growing a table and SORTBY it distinguished no fault or false alarm. Keep reversing edits where the two operations compete for a cell, as in the [spill exchange](spill-addition.md).

**Sensitivity.** In a scratch check of the saved slicer connection I substituted the Bird column's new position for its ID. The first deletion exposed 4 instead of 5. The original check passed all 450 connections.

**Next trial.** In three suitable groups, compare the same command on a fresh sheet and after reopening before the command. Measure extra time. Keep the extra run only if it reveals a wrong result, a refusal or a false alarm missed by reopening only at the end. The [slicer refusals](STATE.md#resume-here) motivate the trial and do not count toward it.

## Third look back, 2026-12-31 00:25 UTC

**The sum can be right while the chart is wrong.** Reversing two independent edits exposed a missing point that a total alone could not detect. The [12 rounds after the scope changed](STATE.md#resume-here) covered 99 minutes on Dec 30. Each row counts whole rounds, including setup and replay, once. It excludes time between rounds.

| Main question (UTC starts) | Minutes | New proven findings |
|---|---:|---|
| Which table does a copy read? 18:28, 18:49 | 17 | 1 [copied table](copied-bird-count.md) |
| Moved inputs and date boundaries, 19:19, 21:49 | 22 | 0, two [questions for Excel](README.md#waiting-for-excel) |
| Names, rules and fills, 19:49, 20:19, 20:49 | 20 | 0 |
| Filtered edits and sorting, 21:19, 22:19, 22:49 | 22 | 0 |
| Does the chart follow the table? 23:19 | 10 | 1 [stale series](chart-table-rows.md) |
| Last matches, 23:49 | 8 | 0 |

The three published cases reproduced both faults again. The pasted column repeats the copy problem. Filtered fills and Manual sorts extend known differences. No rejections or new repairs. The earlier [hidden column repair](https://github.com/DnaCalc/DnaCalc/commit/c2c0823c67c2ca16d5df3f61c2505eb6c5c75900) shows why page counts alone missed blank pages: compare the actual words drawn beyond hidden numbers with those beyond hidden blanks. The 180 recorded pairs agreed after repair.

**Sensitivity.** In an unpublished copy of the saved-file check I made reverse XLOOKUP expect the first match. I5 failed at 168 versus 25. The correct check passed all 3,072 readings.

**Drop routine name reuse.** In the 20-minute sample, the extra validation and formatting checks on 56 list copies and 128 rule copies distinguished no fault or false alarm from checking formulas alone.

**Try reversing independent edits.** In the next three suitable worksheet groups, put an unrelated row or column edit before and after the main change. Compare what the saved chart, rule or formula reads and change one input after reopening. Keep the extra order only if it exposes a new defect or rules out a false alarm missed by the single order. Record minutes and outcomes.

## Comparisons retained from the [first review](https://github.com/DnaCalc/DnaCalc/blob/07ea8340123183821124c1fccec3b5f60527fc24/docs/reviews/codex/METHOD.md#first-look-back-2026-12-29-1331-utc)

1. Compare combined and separate edits with the same final meaning. Check an independent property after both, such as an unchanged neighbouring cell.
2. Compare reference text at entry, after editing and after saving. Change one qualifier, fixed endpoint or spelling to distinguish a change in notation from a change in meaning.

## Second look back, 2026-12-30 00:02 UTC

**Keep both comparisons.** Since 13:31 the two indexes gained 80 proven findings: 40 by 17:33, 28 more by 21:33, five by the 22:00 handoff and seven by 00:01. These [samples](STATE.md) include builds and overlapping work. They do not measure the cost of all 80 findings.

| Activity on Dec 29 (UTC) | Elapsed | New findings in sample |
|---|---:|---|
| Combined vs separate edits, 13:42–48, 14:08–15, 17:33–47 | 27 min | 3: [paste](paste-header.md), [copy](sumif-copy.md) and [Undo before calculation](undo-iteration.md) |
| Reference controls, 13:33–38, 13:49–54, 14:16–24 | 18 min | 3: [checker warning](whole-reentry.md), [named range](named-span.md) and [view binding](whole-binding.md) |
| Compare readers of the same name, 23:53–00:00 | 7 min | 1: [drop-down](renamed-choice.md). Both totals, validation and formatting followed the change in the host trials. |
| VBA loop counters, 23:53:07–23:54:40 | 93 s | 0 in 360 completed comparisons |

**Repairs and double counting.** Verified 15 repairs, none rejected. The original Price paste now works, but `Total` inside `SUBTOTAL` still fails. Keep that report open. The changed DCOUNT also appeared when typing the old value back, so it does not establish a separate Undo fault. The empty list on reopening repeats [manual-list](manual-list.md). The missing highlights follow the [painting policy](../../../crates/calc-host/src/conditional.rs#L13-L18).

**Missed regression:** [CalcVBA's counter repair](https://github.com/DnaCalc/CalcVBA/commit/af2402c18b9b9354f2b157d2e8ae933a33348e13) fixed a loop that advanced without updating the caller's typed variable through a ByRef Variant. Check the caller after the loop as well as the values visited inside it. The 360 neighbouring cases used typed parameters, with a parenthesized copy as the control.

**Sensitivity:** changed only the expected reopened total in an unpublished copy of the working drop-down control, from 44 to 43. Both engine runs flagged the actual 44.

**One trial for next time:** after renaming, give the old name to a different amount and compare two users of the original name. Repeat with a reopen before the edit. Record time and count only faults or false alarms that a formula-only check missed. Keep the extra comparison if it distinguishes one in the next sample of supported edits. Otherwise drop it.
