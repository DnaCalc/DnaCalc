# The same filter on two tables leaves 48 instead of 5

**Open · 2026-12-29 · DNA Calc**

Filter two lists of amounts for positive numbers. The second list's subtotal still includes a hidden 43. Calculate leaves it there. Apply the second filter **again**, changing nothing, and the 43 disappears.

## Two tables in column A

1. Make A1:A2 and A4:A5 separate tables, both headed Amount. Put 2 in A2 and 5 in A5. Put 43 in A7, outside both tables. Enter `=SUBTOTAL(9,A5:A7)` in C1. Hide row 7 by hand. C1 shows 48.
2. Filter the upper table for `>0`, then the lower for `>0`. Neither condition hides a data row. Calculate, then repeat the lower filter. Read C1 after each step.

| Upper / lower | Upper applied | Lower applied | Calculate | Lower applied again |
|---|---:|---:|---:|---:|
| `<9` / `>0` | 48 | 5 | 5 | 5 |
| `>0` / `>0` | 48 | **48** | **48** | 5 |

The first 48 is expected. C1 reads no data row of the upper table. **Filtering the lower table should recalculate C1**, which reads A5. While a condition is active, that calculation omits hidden row 7. The [recorded rules](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L77-L80) cover both points. In [filterhide-table-before, step 8](../../../crates/calc-host/tests/fixtures/engine/filterhide-table-before/excel.json#L37-L40), a table filter that accepts every data row still takes the hidden 128 outside the table out of the total. I did not run this two-table case in Excel.

## Run the comparison

```sh
bash docs/reviews/codex/cases/macros.sh second-filter target/second-filter
```

The [macros](cases/second-filter.txt) differ only in the upper condition. Both interpreter and JIT pass the control and fail the second case. A full rebuild in place of Calculate gives 5. Verified on isolated clean DNA Calc `8404e287515833b4d410d62b2ec9939b819c10b4`, Rust 1.94.1, Linux x86-64, automatic calculation, en-US, no randomness.

The workbook driver reproduced this without VBA. In 144 two-row variants, eight had a wrong subtotal after the second filter, after Calculate and after Redo. All eight had the same condition in the same column, no rows hidden by either filter and a separate manually hidden amount. Reversing the order switched which subtotal was wrong. Moving one table to column B, using different conditions or reapplying the second filter removed the difference. No resize, filter removal or file round trip involved. No matching earlier report or tracker case found.

**Hypothesis:** [the engine's comparison](../../../crates/calc-engine/src/edit.rs#L1095-L1113) accepts any table on the sheet with the same hidden rows and conditions. The old upper table can match the newly filtered lower table, leaving no lower rows to recalculate. [Reapplying an unchanged filter](../../../crates/calc-host/src/session.rs#L2526-L2532) names the actual table range. Check clearing one of two equal conditions as well.
