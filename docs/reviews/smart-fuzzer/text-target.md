# IFNA shows zero for a forecast with a text target

A sales sheet has `=NA()` in A1 for a missing sale. B1 is empty. The period to predict in C1 still says `pending`. The sheet substitutes zero for a missing forecast.

```
=IFNA(FORECAST.LINEAR(C1,A1,IFERROR(B1,0)),0)
```

Excel shows **#VALUE!** for the text in C1. DNA Calc shows **0**. Inside IFNA, DNA Calc gives **#N/A** from A1, so the invalid period goes unnoticed.

With just A1 and B1, `=FORECAST("x",A1,+B1)` and its FORECAST.LINEAR equivalent give #VALUE! in Excel and #N/A in DNA Calc. Using B1 directly or replacing it with zero gives #VALUE! in both. Both give #N/A for a numeric target. Given both targets in C1:C2, both spill #VALUE! then #N/A.

In `crates/calc-fml/src/eval/run.rs`, `call_slice` can return the error in a single cell before the blank without reading the scalar target as a number. The [earlier error](earlier-error.md) concerned two lists without that extra argument.

[Nine questions](text-target.txt) gave four differences and five agreements in each of two fresh workbooks on 2 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `2a5ce9b755`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/text-target.txt`
