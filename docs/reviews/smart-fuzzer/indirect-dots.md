# INDIRECT rejects a range written with two dots

Put 15 in A1, 35 in A2 and the text `A1..A2` in B1. This total uses zero when it cannot read the range.

```
=IFERROR(SUM(INDIRECT(B1)),0)
```

Excel returns **50**. DNA Calc returns **0**. A report that takes its range from a text field can silently lose both amounts.

Even `=INDIRECT("A1..A1")` returns 15 in Excel and `#REF!` in DNA Calc. With `A1..A2`, Excel spills 15 and 35 and ROWS counts two rows. DNA Calc gives `#REF!` in both cases. Reversing the endpoints or using absolute addresses gives the same difference in the total.

Both programs sum `A1:A2` to 50. Both reject one dot, three dots and the R1C1 text `R1C1..R2C1` with FALSE.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `1662237df`.

In `crates/calc-fml/src/reference/text.rs`, `target` splits the reference text into endpoints only at a colon.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/indirect-dots.txt` with [these questions](indirect-dots.txt).
