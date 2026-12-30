# GROUPBY puts a different region first when two amounts tie

A report lists sales by region and product in descending order of amount. For these three rows the first region is **West in Excel** and **East in DNA Calc**.

| Row | A | B | C |
|---|---|---|---|
| 1 | East | Pen | 4 |
| 2 | West | Pen | 4 |
| 3 | East | Pad | 2 |

```
=INDEX(GROUPBY(A1:B3,C1:C3,SUM,0,0,-3,,1),1,1)
```

The final 1 requests a table and −3 sorts by amount. Both programs give 4, 4 and 2. Excel puts West before East for the two pens. DNA Calc puts East first. The choice affects any report that takes a fixed number of rows.

MAX and an ascending sort also put the two pens in different orders. With only the first two input rows, both programs put East first. They also agree when the last argument is left out. All amounts are small integers and every field is filled.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`.

In `crates/calc-func/src/catalogue/grouping.rs`, the table branch of `sort_groups` adds each remaining field in ascending order to break ties. Here the first extra field is the region.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/group-tied-amounts.txt` with [these questions](group-tied-amounts.txt).
