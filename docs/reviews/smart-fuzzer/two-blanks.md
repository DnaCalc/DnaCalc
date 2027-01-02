# A forecast loses the error between two blank inputs

Leave A1 and B1 empty. A report shows zero while sales figures are unavailable.

```
=IFNA(FORECAST.LINEAR(+A1,NA(),+B1),0)
```

Excel gives **0**. DNA Calc gives **#VALUE!**. In Excel, the middle argument still gives #N/A, which IFNA can handle.

The shorter `=FORECAST(+A1,#N/A,+B1)` gives #N/A in Excel and #VALUE! in DNA Calc. The same happens with IFERROR returning the blanks. With `1/0` in the middle, Excel gives #DIV/0! and DNA Calc gives #VALUE!. Both programs give #N/A if either empty cell is used directly. Both give #VALUE! with the blank list before the error.

In `crates/calc-fml/src/eval/run.rs`, `call_slice` checks for an error before the **first** computed blank. The target accepts a blank, so the blank that the function rejects comes later. The direct error between them escapes that check. This also occurred before the change for [errors in a cell](earlier-error.md).

[Eleven questions](two-blanks.txt) gave six differences and five agreements in each of two fresh workbooks on 2 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `2a5ce9b755`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/two-blanks.txt`
