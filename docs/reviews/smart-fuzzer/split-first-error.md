# TEXTSPLIT lets a later error hide an empty delimiter

Put `a,b` in A1, leave B1 blank and enter `=NA()` in B2.

```
=IFNA(TEXTSPLIT(A1,B1:B2),"skip")
```

Excel shows **#VALUE!**. DNA Calc shows **skip**. A report that skips unavailable inputs can therefore hide an invalid delimiter list.

With `{"",#N/A}` as the list, Excel gives `#VALUE!` and DNA Calc gives `#N/A` for either a row or a column delimiter. Put the error first and both give `#N/A`. Empty input text with `{",",#N/A}` also gives `#VALUE!` versus `#N/A`. A direct `#N/A` reaches the cell in both programs.

In `crates/calc-func/src/catalogue/text_format.rs`, `textsplit` returns the error saved by `delimiter_texts` before checking for empty delimiters or empty input text.

[Eight questions](split-first-error.txt) repeated in separate workbooks on 1 January 2027. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `782a3f6b5`.

`cargo xtask cells ask docs/reviews/smart-fuzzer/split-first-error.txt`
