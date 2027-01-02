# REGEXEXTRACT loses a column after an Arabic number sign

Put `=UNICHAR(1536)&"©"` in A1. This puts U+0600, the Arabic number sign, immediately before the copyright symbol. A check for a single text cluster accepts the pair in DNA Calc and rejects it in Excel.

```
=REGEXTEST(A1,"^\X$")
```

Excel gives **FALSE** and DNA Calc **TRUE**. A sheet splitting the same text with `=REGEXEXTRACT(A1,"\X",1)` gets **two columns** in Excel, U+0600 then ©. DNA Calc returns **one cell** containing both. A check with COLUMNS confirms the width even if the first sign is hard to see.

The same test differs with 😀 in place of © or U+06DD in place of U+0600. Both programs accept U+0600 followed by a digit or a letter, and accept © alone.

In `crates/calc-func/src/ported/regex/vm.rs`, `grapheme_end` joins a character in the `Prepend` class to a following symbol. The earlier [flag case](flag-pairs.md) concerns counting regional indicators inside a run. Neither character here is a regional indicator.

[Eight questions](prepend-symbol.txt) gave the same five differences and three agreements in two fresh workbooks on 2 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `9238130ec4`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/prepend-symbol.txt`
