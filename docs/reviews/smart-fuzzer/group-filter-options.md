# GROUPBY repeats a region when a filter removes a row

Enter East and West in A1 and A2, and 10 and 30 in B1 and B2. Keep sales below 20 and ask for the first label under two total settings.

```
=GROUPBY(A1:A2,B1:B2,SUM,0,{0;1},,B1:B2<20)
```

Excel spills **East** and **#VALUE!**. DNA Calc spills **East** twice. A report that reads the second row with `INDEX` and uses `IFERROR` to show `none` displays `none` in Excel and `East` here.

Both programs agree with a single setting, with a filter that keeps both rows, or without a filter. Repeating the same setting `{0;0}` still exposes the difference when only East qualifies. A list of header settings or field relationships gives the same result. With `{TRUE;#N/A}` as the filter and `{0;0}` for the field relationships, Excel returns **#VALUE!** then **East**, while DNA Calc returns **#VALUE!** twice.

The first place to look is where `groupby` calls `filter` in `crates/calc-func/src/catalogue/grouping.rs`. The difference appears on the second call for the array of settings. See also `is_lifted` in `crates/calc-fml/src/eval/run.rs`, which determines when an argument makes a call run once per element.

[Nine questions](group-filter-options.txt) repeated in separate workbooks on 1 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `590d9a79f`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/group-filter-options.txt`
