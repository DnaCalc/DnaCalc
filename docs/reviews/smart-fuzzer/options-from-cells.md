# A total doubles when TRIMRANGE takes its options from two cells

Enter 10 and 30 in A1:A2 and 1 and 2 in B1:B2. Try each formula in AC1.

| Formula | Excel | DNA Calc |
|---|---|---|
| `=SUM(TRIMRANGE(A1:A2,B1:B2))` | 20 | 40 |
| `=SUM(TRIMRANGE(A1,B1:B2))` | 20 | 10 |
| `=MAX(TRIMRANGE(A1:A2,B1:B2))` | 10 | 30 |
| `=SUM(GROUPBY({"East";"West"},A1:A2,SUM,B1:B2,0))` | 0 | 30 |

The two options tell TRIMRANGE to trim leading and trailing blanks in turn. Even with no blanks in the amounts, moving the options from the formula to the sheet changes a report in DNA Calc. The same happens with the column option and with the header setting in GROUPBY.

With `{1;2}` or `B1:B2+0` both programs give 20 for the first total and 0 for the last. With just B1 they give 40 and 30. DNA Calc gives those one-cell totals even with B1:B2.

The two functions share the `TakesRanges` rule in `crates/calc-fml/src/array_form.rs`. It singles out constant arrays and calculated arrays in value arguments. In `crates/calc-fml/src/eval/run.rs`, `admit` decides whether to take one cell or the whole range for such an argument.

[Eleven questions](options-from-cells.txt) repeated in separate workbooks on 1 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `782a3f6b5`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/options-from-cells.txt`
