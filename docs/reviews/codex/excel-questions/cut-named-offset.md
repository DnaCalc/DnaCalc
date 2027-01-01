# Does a name in OFFSET select the offset in the caller's row?

**Yes for a workbook name referring to a range.** Windows Excel 16.0.20729.20116 gave 40, 82 and `#VALUE!` down both columns on opening. Changing B3 to 54 changed 82 to 83. Cutting D1:D3 to the other sheet left both columns unchanged. With B3 at 57 both gave 40, 86 and `#VALUE!` through full calculation and rebuilding. The January 1 recordings agree for [the plain name](../../../../crates/calc-host/tests/fixtures/engine/ms-offsetname-plain/excel.json), [a qualified name](../../../../crates/calc-host/tests/fixtures/engine/ms-offsetname-sheet/excel.json), [explicit `@`](../../../../crates/calc-host/tests/fixtures/engine/ms-offsetname-at/excel.json) and parentheses around [the name](../../../../crates/calc-host/tests/fixtures/engine/ms-offsetname-parens/excel.json) or [the range](../../../../crates/calc-host/tests/fixtures/engine/ms-offsetname-range-parens/excel.json). With [the array constant `{0;1}`](../../../../crates/calc-host/tests/fixtures/engine/ms-offsetname-array/excel.json) instead of a reference, all six sums stayed at 40.

## Does a sheet-local name behave the same way?

The six starting files store both names without `localSheetId`. The [qualified case](../../../../crates/calc-host/tests/fixtures/engine/ms-offsetname-sheet/book.xlsx) stores `[0]!StepsHere`. The original DNA Calc example used two names local to Sheet1. The recordings do not cover those local names or reopening after Cut.

1. Use the [two names and five inputs](../cut-named-offset.md#move-one-of-two-identical-sums) on Sheet1. Enter `=SUM(BirdArea)` in D1:D3 and E1:E3. Record each definition as stored, especially whether Excel added `Sheet1!` to `StepsHere` when defining `BirdArea`.
2. Cut D1:D3 to D1:D3 on a blank sheet. Record the definitions, their scopes, and both columns before and after the cut, then after saving and reopening. Please include the build. If Excel added a prefix on entry, repeat by opening an XLSX file that already stores the plain name and rebuild before cutting.
3. Start fresh for each of `Sheet1!StepsHere`, `@StepsHere`, `(StepsHere)`, `Sheet1!$A$1:$A$2` and `(Sheet1!$A$1:$A$2)` as the second argument of OFFSET. Record the same cells.

I expect the same columns before and after Cut. If the name works like the range, the answers down the column should be 40, 82 and `#VALUE!`. DNA Calc `448c1aee7` gave 40 in all three rows with the plain name, then 40, 82 and `#VALUE!` after the move. Parentheses around the range gave three 40s both times. This question does not add a separate fault.
