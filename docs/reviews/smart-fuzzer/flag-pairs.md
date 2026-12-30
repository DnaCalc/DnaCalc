# REGEXEXTRACT joins part of a second flag to the first

A sheet that splits country flags into columns loses a country. This formula needs no input cells.

```
=REGEXEXTRACT("🇿🇦🇳🇱",".\X",1)
```

Excel spills **two cells**, 🇿🇦 and 🇳🇱. DNA Calc returns **one cell**, 🇿🇦🇳. The four characters are the regional indicators Z, A, N and L. The result keeps Z, A and N and drops L. This matters even when the font shows letters instead of flags.

The smaller `=REGEXEXTRACT("🇿🇦🇳",".\X")` gives ZA in Excel and ZAN in DNA Calc, written here as letters. The same boundary changes `=REGEXTEST("🇿🇦🇳🇱","^.\X.\X$")` from TRUE to FALSE. Both programs agree on a single flag and on the two flags with `\X` alone.

The dot takes one character before `\X` reads a cluster. In `crates/calc-func/src/ported/regex/vm.rs`, `grapheme_end` starts counting regional indicators at that second character. Excel keeps the [pairing from the start of the run](https://www.unicode.org/reports/tr29/tr29-45.html#GB12).

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `7633283bf`.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/flag-pairs.txt` with [these questions](flag-pairs.txt).
