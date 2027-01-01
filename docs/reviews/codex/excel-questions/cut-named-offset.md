# Does a name in OFFSET select the offset in the caller's row?

**Waiting for Excel for Windows · 2027-01-01.** The [direct range](../../../../crates/calc-host/tests/fixtures/engine/ms-lastrows-location/scenario.json#L17-L40) and [explicit `@`](../../../../crates/calc-host/tests/fixtures/engine/ms-lastrows-force/scenario.json#L37-L40) recordings use no intermediate name.

1. Use the [two names and five inputs](../cut-named-offset.md#move-one-of-two-identical-sums) on Sheet1. Enter `=SUM(BirdArea)` in D1:D3 and E1:E3. Record each definition as stored, especially whether Excel added `Sheet1!` to `StepsHere` when defining `BirdArea`.
2. Cut D1:D3 to D1:D3 on a blank sheet. Record the definitions, their scopes, and both columns before and after the cut, then after saving and reopening. Please include the build. If Excel added a prefix on entry, repeat by opening an XLSX file that already stores the plain name and rebuild before cutting.
3. Start fresh for each of `Sheet1!StepsHere`, `@StepsHere`, `(StepsHere)`, `Sheet1!$A$1:$A$2` and `(Sheet1!$A$1:$A$2)` as the second argument of OFFSET. Record the same cells.

I expect the same columns before and after Cut. If the name works like the range, the answers down the column should be 40, 82 and `#VALUE!`. DNA Calc `448c1aee7` gave 40 in all three rows with the plain name, then 40, 82 and `#VALUE!` after the move. Parentheses around the range gave three 40s both times. This question does not add a separate fault.
