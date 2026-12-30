# Replacing a label changes a price from 38 to 110

**Open · 2026-12-30 · DNA Calc**

Find shows a formula that doubles the price in its own row. Replace just the word `Old` with `New` and the formula doubles **all three prices** instead. The change survives saving and reopening. Typing the same label change keeps 38.

## Change one word in the formula Find shows

1. Put 7, 19 and 29 in A2:A4. Set `Range("C3").Formula = "=SUM(A2:A4*2)+N(""Old"")"`. This creates an ordinary formula. Save as XLSX and reopen.
2. Find `Old` in formulas. The only match is C3, `=SUM(@A2:A4*2)+N("Old")`, worth 38. Use Replace or Replace All with `New`.
3. Find `New`. Undo, Redo, save a copy, reopen and rebuild. Compare with entering the formula from step 2 after substituting `New` by hand.

| Action | Formula Find shows after the edit | After | Undo | Redo | Reopened |
|---|---|---:|---:|---:|---:|
| Type the change | `=SUM(@A2:A4*2)+N("New")` | 38 | 38 | 38 | 38 |
| Replace | `=SUM(A2:A4*2)+N("New")` | 110 | 38 | 110 | 110 |
| Replace All | `=SUM(A2:A4*2)+N("New")` | 110 | 38 | 110 | 110 |

**Expected:** [Classic replaces the matched text](../../../crates/calc-skin/src/workbook.rs#L2334-L2341). The `@` is outside the match. It selects A3, so the result should still be 19 × 2. Both labels contribute zero. In `xl/worksheets/sheet1.xml` all three edits leave the same formula body, `SUM(A2:A4*2)+N("New")`. Only the two replacements store it as an array (`t="array" ref="C3"`), with (7 + 19 + 29) × 2 = 110.

## Run both comparisons

```sh
bash docs/reviews/codex/cases/entry.sh replace_price target/replace-price
bash docs/reviews/codex/cases/macros.sh replace-price target/replace-price
```

Both checks fail on clean isolated DNA Calc `c5ae92db9d107392081215c8ee7e35312d30ba49`, Linux x86-64, Rust 1.94.1, automatic calculation, synthetic inputs, no seed. The [first](cases/entry.rs#L1145) uses Classic's workbook port. The [second](cases/replace-price.txt) uses `Range.Replace` on the ordinary formula and two Formula2 controls in en-US. On both the interpreter and JIT the three prices go from 38, 110, 38 to 110, 110, 38 and stay there on XLSM reopen. The explicit `@` control keeps 38. Skipping Replace keeps all three prices. Without `N`, replacing just `2` with `3` in `=SUM(@A5:A7*2)` at C6 with the same prices in A5:A7 also changes the rows used, giving 165 instead of 57. No live Excel run or assumption about Excel's default VBA formula version.

**Hypothesis:** [Find displays](../../../crates/calc-skin-host/src/find.rs#L95-L118) the [formula bar text](../../../crates/calc-skin-host/src/query.rs#L1380-L1393), which [supplies the ordinary formula's `@`](../../../crates/calc-host/src/shown.rs#L22-L35). [Replace](../../../crates/calc-host/src/search.rs#L563-L605) edits the [stored spelling](../../../crates/calc-host/src/search.rs#L191-L220) and reads it back [without an explicit formula form](../../../crates/calc-doc-model/src/input.rs#L121-L127). This lets the [session choose array evaluation](../../../crates/calc-host/src/session.rs#L3817-L3831). [Range.Replace](../../../crates/calc-host/src/automation/range_edits.rs#L400-L412) shares that edit path. Check named ranges and Find by the full displayed formula too. Unlike [OFFSET](offset-price.md), the displayed formula here is correct. Unlike [replacing blanks](replace-blanks.md), this changes only the requested cell. No matching report found in either tracker or earlier reviews.
