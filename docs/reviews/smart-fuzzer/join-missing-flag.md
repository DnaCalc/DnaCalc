# TEXTJOIN adds a separator and a sale drops out of a total

Put `North` in A1, leave A2 blank and put `Box` in A3. Put the product code `North-Box` in B1 and the sale amount 12 in C1.

```
=SUMIF(B1,TEXTJOIN("-",,A1:A3),C1)
```

Excel totals **12**. DNA Calc totals **0**. With the second argument left out, Excel builds `North-Box`. DNA Calc looks for `North--Box` and misses the sale.

The same extra separator appears with an empty string between the labels. Even `=TEXTJOIN("-",,,"Box")` gives `Box` in Excel and `-Box` here. Both programs skip the gap with TRUE and keep it with FALSE or a reference to A2.

In `crates/calc-func/src/catalogue/text_functions.rs`, `textjoin` reads the second argument through `kit::flag`. The logical conversion in `coerce.rs` gives FALSE for both a missing argument and an empty cell.

[Seven questions](join-missing-flag.txt) repeated in separate workbooks on 1 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `782a3f6b5`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/join-missing-flag.txt`
