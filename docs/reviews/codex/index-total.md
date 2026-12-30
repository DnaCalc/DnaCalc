# Re-entering an INDEX total changes 24 to 76

**Open · 2026-12-30 · DNA Calc**

One cell totals the amount in its own row plus 1. Enter the formula text it shows, without changing a character. It now adds 1 to **each of three amounts** and totals all three. The formula still looks the same and the result still fits in one cell. The workbook saves and reopens with 76 instead of 24.

## Put the zero in a cell

1. Put 0 in A1 and 13, 23 and 37 in B2:B4. Set D3 and E3 through `Range.Formula` and F3 through `Range.Formula2`, using the entries below.
2. Read the three cells with FORMULATEXT in row 6. Write each string back through `Formula2` to the cell it came from. For example, E6 holds `=FORMULATEXT($E$3)` and the write is `Range("E3").Formula2 = Range("E6").Value2`.
3. Save a copy as XLSM and reopen it. Rebuild the calculation before each reading.

| Entry | FORMULATEXT shows | Before | After | Reopened |
|---|---|---:|---:|---:|
| D3 `=SUM(INDEX(B2:B4,0)+1)` | `=SUM(@INDEX(B2:B4,0)+1)` | 24 | 24 | 24 |
| E3 `=SUM(INDEX(B2:B4,A1)+1)` | `=SUM(INDEX(B2:B4,A1)+1)` | 24 | **76** | **76** |
| F3 `=SUM(@INDEX(B2:B4,A1)+1)` | `=SUM(@INDEX(B2:B4,A1)+1)` | 24 | 24 | 24 |

**Expected:** the [re-entry rule](../../design/workbook-fuzzer.md#L47) requires the original result. Without the write all three keep 23 + 1 = 24. The `@` in the controls keeps just the value for row 3. Without it, E3 now gives 14 + 24 + 38 = 76. The [Excel recording](../../../crates/calc-host/tests/fixtures/engine/ms-dialect-index/excel.json#L8-L10) shows `=@INDEX(A1:A3,0)` for a literal zero. It does not cover the new case. No live Excel run.

## Run the comparison

```sh
bash docs/reviews/codex/cases/macros.sh index-total target/index-total
```

The [case](cases/index-total.txt) fails on both the interpreter and JIT with `24,24,24/24,76,24/24,76,24`. Verified on isolated clean DNA Calc `c5ae92db9d107392081215c8ee7e35312d30ba49`, Linux x86-64, Rust 1.94.1, automatic calculation, en-US, in-memory workbooks, no randomness. Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED=totals.xlsm` to inspect `xl/worksheets/sheet1.xml`. E3 contains `SUM(INDEX(B2:B4,A1)+1)` in both copies. Without the write it is ordinary with 24. After the write it has `t="array" ref="E3"` and 76. D3 and F3 then store `_xlfn.SINGLE` around INDEX.

Without VBA, entering the host's displayed E3 text gave **24, 76, 24, 76** through entry, Undo and Redo, including after XLSX reopen. Starting with A1 set to 1, 2 or 3 hides the change until A1 becomes zero. Changing B2 to 41 then raised E3 to 104 while F3 stayed at 24. One and four workers, automatic and Manual after Calculate, agreed.

The column selector does it too. Name D4:F4 `Prices`, put 13, 23 and 37 there and enter `=SUM(INDEX(Prices,1,A1)+1)` in E9 through Formula with A1 zero. Both VBA engines refused to read Formula2 directly (dc-17spk.12). Writing the result of `=FORMULATEXT(E9)` to E9 through Formula2 changed 24 to 76, including on XLSM reopen. With a literal zero or explicit `@INDEX` the direct read and write worked and kept 24. Without re-entry the name and direct addresses kept the same results in XLSX and XLSB, even when A1 changed from 3 to 0 after reopening.

**Hypothesis:** the [INDEX selector check](../../../crates/calc-fml/src/eval/legacy.rs#L591-L604) recognizes a literal zero but cannot determine the result shape for `A1` or `0+0`. This can [stop translation](../../../crates/calc-fml/src/eval/legacy.rs#L338-L346). Both [FORMULATEXT](../../../crates/calc-fml/src/assist.rs#L41-L58) and the [formula bar](../../../crates/calc-host/src/shown.rs#L25-L35) then use the text without the `@`. Unlike the [note inside INDEX](index-note.md), this needs neither a computed input array nor TRIMRANGE. [XLOOKUP](lookup-amount.md) has a related fallback on a different argument. No matching report found in the trackers or reviews.
