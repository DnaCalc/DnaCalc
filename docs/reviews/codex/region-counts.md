# Select Current Region stops at a visible count

**Three bird counts total 60. Copying the current region from the first count gives 11.** Starting from the middle count selects all three. From the last count the region is just that cell. There is no blank row.

## Three starting cells give three different regions

1. In a new sheet enter `=SEQUENCE(2,1,11,9)` in A1 and 29 in A3. A1:A3 shows 11, 20 and 29. `=COUNTBLANK(A1:A3)` in E1 gives 0 and `=SUM(A1:A3)` in E2 gives 60.
2. Try Go To Special → Current region from each of the three cells in turn. Start again from A1, copy the resulting selection and use Paste Values at C1.
3. Enter `=SUM(C1:C3)` in E3. Save as XLSX, reopen and rebuild. E3 still gives **11**. Select A1:A3 directly for the copy and it gives **60**.

| How the counts arrived | From A1 | From A2 | From A3 |
|---|---|---|---|
| Typed 11, 20, 29 | A1:A3 | A1:A3 | A1:A3 |
| First two from SEQUENCE | A1 | A1:A3 | A3 |

The [selection rule](../../design/front-end/ledger/clusters.md#L1035-L1036) sets the boundary at a blank. The middle value is a spill result: A1's formula fills A2. Go To Special → Blanks [checks the calculated cells](../../../crates/calc-host/src/special_cells.rs#L349-L354) and finds no blank there. A real empty row between two groups does separate them.

## The command only checks for cells with their own entries

[Ctrl+Shift+* and Ctrl+A](../../../apps/dna-grid/src/lib.rs#L1169-L1170) use the [region queries](../../../apps/dna-skin-runtime/src/edits.rs#L112-L113). Both [Current Region](../../../crates/calc-skin-host/src/special_cells.rs#L186) and [the first stage of Ctrl+A](../../../crates/calc-skin-host/src/special_cells.rs#L207-L208) call [current_region](../../../crates/calc-host/src/filter.rs#L16-L19). Starting at A1 or A3, the search stops at A2 because it has no entry of its own. Starting at A2, it checks the two neighbors and finds both. Ctrl+A can jump straight to the whole sheet when it thinks the region is the single cell already selected.

The [other region search](../../../crates/calc-host/src/filter.rs#L21-L36) also checks the cells filled by formulas. [Create Table with one starting cell](../../../crates/calc-skin-host/src/batch.rs#L1974-L1979) uses the first search too. This is separate from [Select Current Array](current-array-counts.md): the requested region includes the independent 29, and reopening before selecting does not fix it.

## Filtering for 38 leaves 98

Put Birds in A1, `=SEQUENCE(2,1,11,9)` in A2, 29 in A4 and 38 in A5. The four counts are 11, 20, 29 and 38. In C1 enter `=SUBTOTAL(109,A2:A5)` and in C2 enter `=COUNTBLANK(A2:A5)`. C1 gives 98 and C2 gives zero.

On A5 choose Filter → Filter by Selected Cell's Value. **The filter treats 29 as the heading, hides nothing and saves 98.** Reapply and reopening both leave 98. Select A1:A5 and turn on Filter before choosing the same command on A5, and C1 gives 38. Entering 11 and 20 separately also gives 38 without selecting the list first.

[Classic sends the active cell](../../../apps/dna-skin-runtime/src/edits/cells.rs#L141-L144). With no filter yet, [the workbook looks for the current region](../../../crates/calc-host/src/filter.rs#L186-L210). Looking up from A5 it stops at A3, so the file has `autoFilter ref="A4:A5"` and the correct criterion 38. The filter can [grow down](../../../crates/calc-host/src/filter.rs#L736-L740) but cannot recover the missing rows above. [Turning on Filter from A5 alone](../../../crates/calc-host/src/filter.rs#L124-L134) makes the same choice. On A4 the command refuses to filter because it thinks the cell is a heading.

I varied the starting cell, list length and reopening first. All 192 trials with typed counts or separate formulas worked. So did all 32 with SEQUENCE and the full list selected before turning on Filter. Of the 64 with SEQUENCE and only one cell selected, **16 gave too large a subtotal and 16 refused**. Turning on Filter first from that cell made no difference.

Undo restored the prior state in all 272 accepted trials. Redo, Reapply, full calculation and reopening repeated each result. I checked 1,496 counts, the filter ranges and criteria, hidden rows and subtotals in the 272 files. In the 16 pairs with different totals, only the worksheet part differed.

## Run the cases

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh region_counts target/region-review
bash docs/reviews/codex/cases/entry.sh filter_region_counts target/region-review
```

The [copy case](cases/entry.rs#L3222-L3263) uses Classic's workbook queries and copy commands. Both controls pass. The final comparison with the typed counts fails on clean isolated master `60257dfb0e37198e07772383525fb6a2a08279c1`, Linux x86-64. Both this case and the [filter case](cases/entry.rs#L3396-L3434) failed their final comparisons on clean isolated builds of `bcb661bf9` and `7862f2cfe43ebe2fb82415835810cce9bab9c730`. No browser, physical key or live Excel run.

I compared 240 selections with 240 direct copies. I used rows and columns, three or five counts under a heading, a final 97 with or without an intervening blank, five starting cells and a fresh or reopened sheet. All 160 cases with typed counts or separate formulas worked. **72 of the 80 with SEQUENCE selected too little and reduced the pasted total.** The other eight started at 97 beyond a real blank. Ctrl+A chose the wrong extent in the same 72 cases, including 16 jumps to the whole sheet. Blanks found every real gap and no others. I checked Undo, Redo, full calculation and reopening, then checked 2,192 pasted cells and the totals directly in 480 XLSX files. All 168 unaffected pairs matched part for part.
