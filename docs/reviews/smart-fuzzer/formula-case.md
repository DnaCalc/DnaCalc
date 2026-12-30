# FORMULATEXT keeps a function name in lower case

A check for totals uses FIND to look for `SUM(` in a formula. When the formula was entered in lower case, the check returns **TRUE in Excel** and **FALSE in DNA Calc**.

```
A1 = =sum(b1:b3)
B1 = 12
B2 = 18
B3 = 20
=ISNUMBER(FIND("SUM(",FORMULATEXT(A1)))
```

Both calculate 50. Excel returns `=SUM(B1:B3)` from FORMULATEXT. DNA Calc returns `=sum(B1:B3)`. Both checks succeed when SUM is entered in capitals or when the check uses SEARCH, which ignores case.

The smaller example is `=sum(1)` in A3. Excel returns `=SUM(1)` for `=FORMULATEXT(A3)`. DNA Calc returns `=sum(1)`. A range of formulas also showed the difference for AVERAGE, IF, MAX, MIN, LET and COUNTIF.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `7633283bf`.

In `crates/calc-fml/src/assist.rs`, `worksheet_formula_display` calls `display_formula_tokens`. The function call handling strips file prefixes but keeps the spelling of an ordinary call.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/formula-case.txt` with [these questions](formula-case.txt).
