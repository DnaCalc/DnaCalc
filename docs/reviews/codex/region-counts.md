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

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh region_counts target/region-review
```

The [case](cases/entry.rs#L3222-L3263) uses Classic's workbook queries and copy commands. Both controls pass. The final comparison with the typed counts fails on clean isolated master `60257dfb0e37198e07772383525fb6a2a08279c1`, Linux x86-64. No browser, physical key or live Excel run.

I compared 240 selections with 240 direct copies. I used rows and columns, three or five counts under a heading, a final 97 with or without an intervening blank, five starting cells and a fresh or reopened sheet. All 160 cases with typed counts or separate formulas worked. **72 of the 80 with SEQUENCE selected too little and reduced the pasted total.** The other eight started at 97 beyond a real blank. Ctrl+A chose the wrong extent in the same 72 cases, including 16 jumps to the whole sheet. Blanks found every real gap and no others. I checked Undo, Redo, full calculation and reopening, then checked 2,192 pasted cells and the totals directly in 480 XLSX files. All 168 unaffected pairs matched part for part.
