# What does TRIMRANGE show for two trim choices?

**Waiting for Excel for Windows · 2027-01-01.** DNA Calc gives 11 for the sum of two ranges inside one formula, but `#VALUE!` when the sum reads those ranges from the sheet. This is a question, not a confirmed fault. Excel can [take the first cell of each reference inside SUM](../../../../crates/calc-fml/src/eval/run.rs#L5240-L5243). That does not tell us what the sheet should display.

On a blank sheet put 0 and 1 in A1:A2 and the bird counts 11, 29 and 47 in I2:I4. Leave I1 and I5 blank. Enter these formulas and record the Excel build, the spill address and each result after calculation and after saving and reopening.

| Cell | Formula | DNA Calc e4398b163 |
|---|---|---|
| D4 | `=TRIMRANGE(I1:I5,A1:A2)` | `#VALUE!` in D4 and D5 |
| F1 | `=SUM(TRIMRANGE(I1:I5,A1:A2))` | 11 |
| F2 | `=SUM(D4#)` | `#VALUE!` |
| F3 | `=ROWS(TRIMRANGE(I1:I5,A1:A2))` | 2 |
| F4 | `=COLUMNS(TRIMRANGE(I1:I5,A1:A2))` | 1 |

Change A1:A2 to 3 and 2, then I2 to 53. Only F1 changed in DNA Calc, to 53. Repeat with `A1:A2+0` instead of `A1:A2` in all four TRIMRANGE calls. I expect the same results for both ways of supplying the choices. Does Excel show two errors in D4:D5, or does it put the first cells of the two ranges there too?
