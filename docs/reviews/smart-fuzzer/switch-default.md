# A SWITCH default adds a fee of 25 to an open order

Leave A1 empty and type `Open` in B1. A report charges 25 if the amount it selects is blank.

```
=IF(ISBLANK(SWITCH(B1,"Paid",0,IFERROR(A1,0))),25,0)
```

Excel gives **0**. DNA Calc gives **25**. There is no match for `Open`, so SWITCH takes its last argument. Excel gives the report a number, zero. DNA Calc passes on a blank.

With just A1 empty, `=SWITCH(1,2,0,+A1)&""` gives the text `0` in Excel and empty text in DNA Calc. The same difference occurs with IFERROR or IFNA in the default. Both programs give `0` for the matched case `=SWITCH(1,1,+A1,0)&""` and empty text for the direct reference `=SWITCH(1,2,0,A1)&""`. A final TRUE in IFS also gives `0`.

The [earlier work on matched cases](../../architecture/RECALC_CONTRACT.md) (dc-ejvk.4) left defaults unmeasured. In `crates/calc-fml/src/eval/run.rs`, `admit_arguments` records computed blanks at the even positions after the selector, counting from zero. The last argument of a SWITCH with a default has an odd position.

[Ten questions](switch-default.txt) gave the same five differences and five agreements in two fresh workbooks on 2 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `7a035371fb`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/switch-default.txt`
