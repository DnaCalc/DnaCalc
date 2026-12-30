# FILTERXML returns fields of the same item in reverse order

A sheet reads a price and quantity from one item. With `<x price='5' qty='2'/>` in A1, Excel returns **5** for the first field and DNA Calc returns **2**.

```
=INDEX(FILTERXML(A1,"//x/@*"),1)
```

The difference is visible without INDEX or input cells. In two new workbooks this formula spilled 1 then 2 in Excel and 2 then 1 in DNA Calc.

```
=FILTERXML("<x a='1' b='2'/>","//@*")
```

With price, quantity and tax in that order, Excel returned 5, 2, 1 and DNA Calc returned 1, 2, 5. Selecting the attributes together by name also reversed the values. Selecting just one by name gave the same value in both programs.

Tested on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`.

In `crates/calc-func/src/catalogue/text_format.rs`, `filterxml` uses `nodes.document_order()` to build the result column. The order of attributes of a single element determines which value the sheet uses first.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/xml-attributes.txt` with [these questions](xml-attributes.txt).
