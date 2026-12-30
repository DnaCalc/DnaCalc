# FILTERXML counts a symbol differently when testing part of a code

A report totals entries whose code ends in A after the first character. With the text below in A1, the total is **5 in Excel** and **8 in DNA Calc**.

```
<r><i n='3' s='😀A'/><i n='5' s='XA'/></r>
=SUM(FILTERXML(A1,"//i[substring(@s,2)='A']/@n"))
```

Excel selects only XA. DNA Calc includes 😀A too. Starting at position 3 selects only 😀A in Excel and gives `#VALUE!` in DNA Calc. Testing `string-length(@s)=2` or `contains(@s,'A')` selects both entries in both programs.

The small case `=FILTERXML("<x>😀A</x>","/x[substring(.,2)='A']")` gives `#VALUE!` in Excel and the text 😀A in DNA Calc. Replacing the emoji with 𠀀 gives the same difference. Both characters take two UTF-16 code units.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`.

In `crates/calc-func/src/catalogue/text_format.rs`, `filterxml` calls `expression.evaluate` for the XPath selection. The difference is visible in the positions used by `substring` inside that selection.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/xml-code-position.txt` with [these questions](xml-code-position.txt).
