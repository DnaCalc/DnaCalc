# What does TRIMRANGE show for two trim choices?

**Windows Excel 16.0.20729.20116 also shows two `#VALUE!` errors.** Both [the range](../../../../crates/calc-host/tests/fixtures/engine/creator-trim-choices-range/excel.json) and [the array expression](../../../../crates/calc-host/tests/fixtures/engine/creator-trim-choices-array/excel.json) spill into D4:D5. SUM of that spill gives `#VALUE!`. SUM with TRIMRANGE inside it gives 11. DNA Calc agreed in all eight recorded states.

On a blank sheet put 0 and 1 in A1:A2 and the bird counts 11, 29 and 47 in I2:I4. Leave I1 and I5 blank. Enter these formulas. The opening values are the same with `A1:A2+0` in place of `A1:A2` in all four TRIMRANGE calls.

| Cell | Formula | DNA Calc e4398b163 |
|---|---|---|
| D4 | `=TRIMRANGE(I1:I5,A1:A2)` | `#VALUE!` in D4 and D5 |
| F1 | `=SUM(TRIMRANGE(I1:I5,A1:A2))` | 11 |
| F2 | `=SUM(D4#)` | `#VALUE!` |
| F3 | `=ROWS(TRIMRANGE(I1:I5,A1:A2))` | 2 |
| F4 | `=COLUMNS(TRIMRANGE(I1:I5,A1:A2))` | 1 |

Change A1 to 3 and F1 becomes 22. Change A2 to 2 and F1 returns to 11. Change I2 to 53 and F1 becomes 53. No other result changed. The recordings stop there, before saving and reopening.
