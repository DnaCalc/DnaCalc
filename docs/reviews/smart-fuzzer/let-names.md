# A check reports a change to a formula that still uses the same quantity

A1 contains `=LET(Qty,12,qty)` and A2 contains `=LET(Qty,12,Qty)`. Both return 12. A check for a change to the formula gives **TRUE in Excel** and **FALSE in DNA Calc**.

```
=EXACT(FORMULATEXT(A1),FORMULATEXT(A2))
```

Excel shows `=LET(Qty,12,Qty)` for both. DNA Calc keeps the lower-case use of `qty` in A1. With `=LET(qty,12,QTY)`, Excel uses lower case in both places. The spelling follows the declaration. LAMBDA parameters and a LET with two names behave the same way. Both programs preserve `"qty"` in a quoted string.

The [earlier repair](formula-case.md) covers built-in function names. Here the function names already agree. In `crates/calc-fml/src/assist.rs`, `display_formula_tokens` handles calls and file prefixes but leaves references to local names as entered.

[The nine questions](let-names.txt) gave the same five differences and four agreements twice in separate workbooks on 2 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `1006b0a3f0`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/let-names.txt`
