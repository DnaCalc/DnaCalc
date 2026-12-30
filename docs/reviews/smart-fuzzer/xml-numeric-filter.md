# FILTERXML includes extra amounts in a total

A report adds the positive entries in an XML file. With `<r><x>+2</x><x>3</x></r>` in A1, the formula below returns **3 in Excel** and **5 in DNA Calc**.

```
=SUM(FILTERXML(A1,"//x[.>0]"))
```

Both programs read the unfiltered entries as 2 and 3. The difference enters when the path compares each entry with zero. Excel keeps only 3. Replacing `+2` with `2E1` gives 3 in Excel and 23 in DNA Calc. With plain `2` both totals are 5. The same difference occurs when the filter compares an attribute.

The smallest case is `=FILTERXML("<x>+2</x>","//x[.>0]")`. Excel gives `#VALUE!` for an empty selection and DNA Calc returns 2.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`.

In `crates/calc-func/src/catalogue/text_format.rs`, `filterxml` selects nodes with `expression.evaluate` before `filterxml_value` reads each selected value. An explicit `number(@p)` in a comparison also lets through the extra entries.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/xml-numeric-filter.txt` with [these questions](xml-numeric-filter.txt).
