# GROUPBY puts the wrong amount first when a category is blank

A report takes the first amount from a descending summary. Excel returns **30** and DNA Calc returns **10**. The amounts in the summary are right, but the rows are reversed.

Put `North` in A1, leave A2 empty and put 10 and 30 in B1 and B2. Enter

```
=INDEX(GROUPBY(A1:A2,B1:B2,SUM,0,0,-1,,1),1,2)
```

The final 1 requests a table and −1 sorts the category column in descending order. The inner GROUPBY spills these two rows. The blank category displays as 0.

| Row | Excel | DNA Calc |
|---|---|---|
| First | 0, 30 | North, 10 |
| Second | North, 10 | 0, 30 |

MAX in place of SUM gives the same reversal. The two programs agree for ascending order, for the default hierarchy and for a descending SORT of the input cells.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`.

In `crates/calc-func/src/catalogue/grouping.rs`, `sort_groups` places a blank after a nonblank before it applies the sort direction. This also happens in table mode.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/group-blank-first.txt` with [these questions](group-blank-first.txt).
