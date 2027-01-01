# A blank forecast hides an earlier error

A report adds up squared forecast errors. It uses zero until an actual figure is available. Put `=NA()` in A1 for the missing actual and leave the forecast in B1 empty.

```
=IFNA(SUMXMY2(A1,IFERROR(B1,0)),0)
```

Excel gives **0**. DNA Calc gives **#VALUE!**. Inside IFNA, Excel preserves A1’s **#N/A** and DNA Calc reports **#VALUE!** for the blank in the second argument.

The same difference appears in `=CORREL(A1,+B1)`, PEARSON, SLOPE and PROB. Both programs give #N/A with `=CORREL(A1,B1)` or `=CORREL(#N/A,+B1)`. Both give #VALUE! when the blank comes first or the first reference covers A1:A2.

The blank check in `crates/calc-fml/src/eval/run.rs` calls `refuses_a_blank_value`. It checks for earlier error values while the first argument can still be a reference to the cell holding the error.

[Twelve questions](earlier-error.txt) repeated in fresh workbooks on 1 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `69c9f7cb8`. The same eight differences and four matching controls remained on `39b468ae3`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/earlier-error.txt`
