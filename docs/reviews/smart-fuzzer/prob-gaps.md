# PROB gives the wrong error when the numbers are one row apart

Put 10 in A1 and 1 in B2. Leave A2 and B1 blank.

```
=PROB(A1:A2,B1:B2,10)
```

Excel gives **#NUM!**. DNA Calc gives **#DIV/0!**. A check using ERROR.TYPE reports 6 in Excel and 2 here. It can mistake probabilities entered one row too low for an empty column.

Replacing both blanks with text gives the same difference. If the entire probability column is blank, both give `#DIV/0!`. With the probability 1 on the same row as 10, both give 1. Both give 0.25 for the first outcome in a complete two-row example.

In `crates/calc-func/src/catalogue/statistics.rs`, `prob_of_bounds` counts positions with a number in both lists. With no such position it returns `#DIV/0!` before checking the probability sum.

[Six questions](prob-gaps.txt) repeated in separate workbooks on 1 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `782a3f6b5`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/prob-gaps.txt`
