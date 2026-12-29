# A note inside INDEX changes a saved total from 3 to 16

**Open · 2026-12-29 · DNA Calc**

Reading a formula with `Formula2` and writing that very string back fills an extra cell. A note that says `Use TRIMRANGE later` is safe. Add the parentheses in `Use TRIMRANGE() later` and the total more than quintuples. Both versions give 3 before the read and write.

## One extra amount

1. Put 2 and 11 in A1:B1, 3 and 13 in A2:B2. Leave E1 blank. Put `=SUM(D1:E1)` in F1.
2. Set D1 through `Range.Formula` to `=INDEX(A1:B2+N("Use TRIMRANGE() later"),2)`. D1 and F1 show 3.
3. Run `Range("D1").Formula2 = Range("D1").Formula2`. D1 still shows 3. E1 now shows 13 and F1 shows **16**. Save a copy, reopen and rebuild the calculation. The extra amount stays.

| What INDEX reads | Formula2 starts with | F1 before / after / reopened |
|---|---|---|
| `A1:B2+N("Use TRIMRANGE later")` | `=@INDEX` | 3 / 3 / 3 |
| `A1:B2+N("Use TRIMRANGE() later")` | `=INDEX` | 3 / 16 / 16 |
| `TRIMRANGE(A1:B3)+0` with row 3 empty | `=INDEX` | 3 / 16 / 16 |

Omit step 3 and all three keep 3 through reopen. The text passed to N contributes zero either way. DNA Calc's [re-entry rule](../../design/workbook-fuzzer.md#L47) requires the same result. The [recorded rule for INDEX of a computed array](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L90) explains the `@` that keeps just one amount. [Excel's recording](../../../crates/calc-host/tests/fixtures/engine/ms-criteriaform-index/excel.json#L12) shows `=@INDEX(D1:D3+0,2)`. No Excel run of these new examples.

## Run the comparison

```sh
bash docs/reviews/codex/cases/macros.sh index-note target/index-note
```

The [three macros](cases/index-note.txt) run in the [ordinary macro workbook](../../../crates/calc-host-vba/tests/ordinary_macros.rs#L140) with in-memory XLSM copies. The interpreter and JIT each pass the control and fail the other two. Verified on isolated clean DNA Calc `8404e287515833b4d410d62b2ec9939b819c10b4`, Linux x86-64, Rust 1.94.1, automatic calculation, default US settings, no randomness. No matching tracker or earlier review found. Unlike dc-v3ikr.50 and .68 there is no name or range change.

**Hypothesis:** [the INDEX exception](../../../crates/calc-fml/src/eval/legacy.rs#L583-L603) in `74d800aed` searches the entire first argument for `TRIMRANGE(`. It matches a string literal as well as a call, and treats arithmetic on a trimmed range like the reference itself. [Formula2](../../../crates/calc-host/src/automation/formula.rs#L754-L777) uses this decision. Check the formula bar and FORMULATEXT too. A separate workbook scenario using the displayed text changed the sum, Undo restored it and Redo changed it again.
