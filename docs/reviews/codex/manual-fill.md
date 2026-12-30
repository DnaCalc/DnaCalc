# Fill Down and Paste change a pending total from 4 to 10

**Open · 2026-12-30 · DNA Calc**

In Manual calculation, a user copies one amount into two rows and adds them. **Fill Down and clipboard Paste give 10 before Calculate.** Copying the same cell by dragging gives 4. Pasting the total as a value makes the difference permanent.

## Three rows

1. In a new workbook enter 1, 2 and 3 in A1:A3. Enter `=A1*2` in B1. Switch to Manual. Change A1 to 10. B1 still shows 2.
2. Select B1:B3 and press Ctrl+D. For comparison, start again and copy B1 to B2:B3 with ordinary Paste, or copy B1 by dragging first to B2 then to B3. All three ways put `=A2*2` in B2 and `=A3*2` in B3.
3. Enter `=B2+B3` in M1. Before calculating, copy M1 and paste just its value into K1. Calculate, save as XLSX and reopen.

| Classic workbook request | B2, B3 before Calculate | New M1 | M1 after Calculate | Reopened K1 |
|---|---|---:|---:|---:|
| Copy range twice | 2, 2 | 4 | 10 | 4 |
| Fill Down | 4, 6 | 10 | 10 | **10** |
| Copy and Paste All | 4, 6 | 10 | 10 | **10** |

**Expected:** the copied formulas bring the 2 that B1 shows. In the [recorded six-row workbook](../../../crates/calc-host/tests/fixtures/engine/manual-range-ops/scenario.json), Excel 16.0.20625.20108 [fills 2 into B2:B6, copies pending values, fills right and gives 4 for M1](../../../crates/calc-host/tests/fixtures/engine/manual-range-ops/excel.json#L11-L28). The [host tests](../../../crates/calc-host/tests/manual_range_ops.rs#L54-L77) use the workbook's copy command and [check M1](../../../crates/calc-host/tests/manual_range_ops.rs#L112-L122). No live Excel run here.

## Run the comparison

```sh
bash docs/reviews/codex/cases/entry.sh manual_fill
```

The [test](cases/entry.rs#L1078) exercises the Classic workbook port, without a browser. It compares the formula text, the numbers by bits and the reopened literal. On clean isolated master `727c33869171a7d238b0bc2cc313a6e38e618a57` it prints all three rows and fails on the last two. Linux x86-64, Rust 1.94.1, new default workbook, no random input.

In a separate 128-workbook comparison I copied the last filled cell straight to K1 as a value. I varied two or six rows or columns, empty cells or formulas showing 37, and whether I undid and redid the operation. In Manual, all 16 direct workbook copies saved 2. All 16 Classic fills, 16 clipboard Paste All and 16 clipboard Paste Formulas saved 4 or 12. Undo restored the previous contents. Redo brought the discrepancy back. All 64 automatic cases correctly saved 4 or 12. I checked K1 in the worksheet XML and after reopening.

## The fill handle and Paste Transpose also calculate early

Repeating the same comparison with the [fill handle](../../../apps/dna-grid/src/fill_handle.rs#L448-L481), both a normal drag and choosing Copy Cells gave 4 or 12 in all 32 Manual cases. Sending the entire fill plan to the workbook preserved 2 in all 16. All 48 automatic cases agreed.

For a second example use [creator-transpose-manual](../../../crates/calc-host/tests/fixtures/engine/creator-transpose-manual/scenario.json). In Manual change A1 from 3 to 7, then transpose A1:C1 onto F1. Excel 16.0.20729.20116 [shows 7, 4, 8, even after calculating F3 alone](../../../crates/calc-host/tests/fixtures/engine/creator-transpose-manual/excel.json#L11-L21). Both [Paste Transpose](../../../apps/dna-skin-runtime/src/edits/paste.rs#L6-L12) and Paste Special with Transpose checked gave **7, 8, 16**. The copied formulas were correct. Pasting the value of F3 into K1 saved 16 instead of 8. Calculating F2:F3 together gave 8 and 16 on all paths. All 16 Classic Manual copies differed, all eight direct plans agreed and all 24 automatic copies agreed. Varied fixed and relative references, prior contents and Undo and Redo.

## Where the requests differ

**Hypothesis:** the [Fill Down and Fill Right requests](../../../apps/dna-skin-runtime/src/edits/cells.rs#L12-L13) and [clipboard Paste](../../../apps/dna-kit/src/paste_special.rs#L815-L824) lose the source of the copied values. Both [Fill and the fill handle](../../../crates/calc-skin-host/src/batch.rs#L1781-L1817) and [PasteCopied](../../../crates/calc-skin-host/src/batch.rs#L1650-L1688) take edits out of the plan. [CopyRange keeps the plan](../../../crates/calc-skin-host/src/batch.rs#L989-L1024), so [the session](../../../crates/calc-host/src/session.rs#L2436-L2439) can [carry the values](../../../crates/calc-host/src/session.rs#L2535-L2563).

This differs from [Manual Sort](manual-sort.md), which moves existing rows using a sort mapping. There is no sort here. The direct command covered by closed dc-brv78 and dc-7fpkr works. A new formula and a saved literal both see the change, unlike the subscriber issue dc-v3ikr.12. No matching open report found in either tracker or review index.
