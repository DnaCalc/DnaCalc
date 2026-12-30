# Classic Sort calculates an amount in Manual before it is copied

**Open · 2026-12-30 · DNA Calc**

After changing a quantity, a user sorts two rows and copies the amount shown into a report. Classic changes the amount from **100 to 50** during the sort. Paste Values makes the change permanent. The workbook's own sort command moves the same row with 100 intact.

## Two sales

1. Enter 10 and 20 in G1:G2 and `=G1*10` and `=G2*10` in H1:H2. Switch to Manual. Change G1 to 5. H1 still shows 100.
2. Sort G1:H2 by G descending, without headings. G2 is now 5 and H2 contains `=G2*10`. **Do not calculate yet.**
3. Copy H2 and paste just its value in K1. Calculate, save as XLSX and reopen.

| Sort in Manual | H2 after sorting | H2 after Calculate | K1 on reopening |
|---|---:|---:|---:|
| Workbook command | 100 pending | 50 | 100 |
| Classic workbook port | 50 calculated | 50 | **50** |

**Expected:** move the 100 with its row and wait for Calculate. In [the recorded six-row example](../../../crates/calc-host/tests/fixtures/engine/manual-range-ops/scenario.json#L71-L101), Excel 16.0.20625.20108 [shows 100 in H1, changes G1 from 10 to 5, then moves 5 and 100 to G6:H6](../../../crates/calc-host/tests/fixtures/engine/manual-range-ops/excel.json#L29-L37). Calculation stays pending throughout. The [host test](../../../crates/calc-host/tests/manual_range_ops.rs#L79-L110) uses the workbook command. No live Excel run here.

## Run the comparison

```sh
bash docs/reviews/codex/cases/entry.sh manual_sort
```

The [case](cases/entry.rs#L927) uses the [Sort dialog's request](../../../apps/dna-kit/src/sort_dialog.rs#L87-L93) without driving a browser. It checks the formula and the numbers by bits, then fails on the reopened literal. Reproduced on clean isolated master `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, Linux x86-64, Rust 1.94.1, default new workbook, no random input.

In 16 comparisons with two or six rows, with and without Undo and Redo before copying, all four Classic Manual saves had 50 and all four workbook-command Manual saves had 100. All eight automatic saves correctly had 50. In the two-row XLSX files the H2 formula and final value agreed. K1 held `<v>50</v>` or `<v>100</v>` with no formula. A second comparison showed the same early calculation with fixed references to cells outside the sort, with and without a table.

## Where to look

**Hypothesis:** the [Classic edit](../../../crates/calc-skin-host/src/batch.rs#L3176-L3204) gets [the edits without the row mapping](../../../crates/calc-host/src/actions.rs#L2731-L2740). [The ordinary edit path](../../../crates/calc-skin-host/src/lib.rs#L1900-L1909) can then [treat moved formulas as entries](../../../crates/calc-host/src/session.rs#L4504-L4524). The [direct command](../../../crates/calc-host/src/session.rs#L2503-L2516) keeps the mapping and the values. Check sorting from a filter arrow too.

The closed dc-brv78 fixed values staying at their old positions in the direct command. Here that would leave **200**, not 50. This also differs from dc-utpc6 (refusal) and dc-v3ikr.12 (a missing update to subscribers). A fresh cell query and a saved literal both show the difference. No matching open report found in either tracker or the review indexes.
