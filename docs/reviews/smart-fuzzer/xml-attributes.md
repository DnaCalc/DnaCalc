# FILTERXML puts identifiers where a report expects amounts

A sheet reads two fields per sale and adds the first field of each pair. The amounts are 45 and 75. With the text below in A1, the total is **120 in Excel** and **46 in DNA Calc**. The sheet has added the identifiers 12 and 34.

```
<sales><i amount='45' id='12'/><i amount='75' id='34'/></sales>
=SUM(CHOOSEROWS(FILTERXML(A1,"//i/@id | //i/@amount"),1,3))
```

Excel returns 45, 12, 75, 34 in a column. DNA Calc returns 12, 45, 34, 75. Put the identifier first in both items and the columns agree. When the order differs between items, only the pair with the amount first differs. Selecting either field alone agrees.

The small case `=FILTERXML("<x a='1' b='2'/>","//@*")` returns 1 then 2 in Excel and 2 then 1 in DNA Calc.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`.

In `crates/calc-func/src/catalogue/text_format.rs`, `filterxml` uses `nodes.document_order()` to build the result column. The difference is in the order of attributes of one element.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/xml-attributes.txt` with [these questions](xml-attributes.txt).
