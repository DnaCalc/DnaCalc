# Writing back the same formula replaces a table of sales with a fee

**Open · 2026-12-29 · DNA Calc**

A table of sales and a fee of 3 add up to 39. Rename the table and the total is still 39. A macro that reads and writes back the displayed formula changes 39 to **6**. The formula looks identical but no longer follows sales. The file reopens with 6 instead of 51 after the next sale changes.

## One table and one formula

1. Make A1:A3 a table named `Sales`, with header Amount and amounts 17 and 19. Put `=LET(Orders,3,SUM(Sales)+Orders)` in C1.
2. Rename the table `Orders`. C1 still gives 39, including after rebuilding. The displayed formula is `=LET(Orders,3,SUM(Orders)+Orders)`.
3. Run `Range("C1").Formula2 = Range("C1").Formula2`. Read C1, change A3 to 31, save a copy, reopen it and rebuild.

| Variant | Before rename | Renamed | After write | A3 = 31 | Reopened |
|---|---:|---:|---:|---:|---:|
| Name the fee `fee` | 39 | 39 | 39 | 51 | 51 |
| Name it `Orders`, omit the write | 39 | 39 | 39 | 51 | 51 |
| Use `SUM(Sales[Amount])` | 39 | 39 | 39 | 51 | 51 |
| Name it `Orders`, write back the formula | 39 | 39 | **6** | **6** | **6** |

**Expected:** re-entering the displayed text keeps the formula's meaning, as required by [the workbook comparison](../../design/workbook-fuzzer.md#L47). No sale changed at step 3 until the edit to A3. Then 17 + 31 + 3 gives 51. This is a loss of the original reference on readback, not a claim that a bare `Orders` inside LET should override the local name.

## Reproduce

```sh
bash docs/reviews/codex/cases/macros.sh table-let target/table-let
```

The [case](cases/table-let.txt) runs the first and last rows through both VBA engines with the ordinary macro workbook and in-memory XLSM copies. Both pass the control and fail the last row. Both also gave 6 with `=LAMBDA(Orders,SUM(Sales)+Orders)(3)`. Verified on isolated clean DNA Calc `0354694cb47f90a30077b521e7c3ef08512fc721`, Linux x86-64, Rust 1.94.1, automatic calculation, en-US, no randomness. No live Excel run.

The workbook driver independently gave 39, 6, 39, 6 across re-entry, Undo and Redo with the **same displayed text**, also read by FORMULATEXT. Its `reentry` check found `SUM(Orders[])` before re-entry and `SUM(_xlpm.Orders)` after. The latter sums just the fee. The table rename works. The ambiguity appears when [Formula2](../../../crates/calc-host/src/automation/formula.rs#L754-L777) [drops the empty brackets](../../../crates/calc-fml/src/reference/structured.rs#L195-L205). [Restoring table references](../../../crates/calc-fml/src/reference/structured.rs#L225-L237) excludes [names declared by LET and LAMBDA](../../../crates/calc-fml/src/reference/structured.rs#L394-L416).

Copying a sheet can create the collision without a deliberate rename. In the same workbook I named the fee `Sales3` and replaced the rename with `s.Copy After:=s`. DNA Calc named the copied table `Sales3`. On that copy the same read and write changed 39 to 6 in both engines. The `fee` control kept 39 and then 51 through reopen.

No earlier report found. The closed dc-2gup3 covers ordinary whole-table spelling. In dc-hkebk item 4 a formula names something missing or a function before the rename. Here both references resolve before and after the rename.
