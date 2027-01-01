# A single filter cell lets both sales into a two-field GROUPBY report

Enter these two sales, with a TRUE value in each cell of column D.

| A | B | C | D |
|---|---|---|---|
| East | Box | 10 | TRUE |
| West | Bag | 30 | TRUE |

```
=IFERROR(SUM(GROUPBY(A1:B2,C1:C2,SUM,0,0,,D1)),0)
```

Excel shows **0**. DNA Calc shows **40**. A filter pointing to one cell instead of the full column can make a summary look complete. Even `=GROUPBY(A1:B2,C1:C2,SUM,0,0,,TRUE)` gives `#VALUE!` in Excel and both sales here.

With just the region as the grouping field, a single TRUE works in both programs. With both fields, using D1:D2, testing `C1:C2>0` or leaving the filter out gives 40 in both. Both reject FALSE.

In `crates/calc-func/src/catalogue/grouping.rs`, `filter` repeats one flag for every data row without considering the number of grouping fields.

[Eight questions](two-fields-one-flag.txt) repeated in separate workbooks on 1 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `590d9a79f`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/two-fields-one-flag.txt`
