# FILTERXML drops an order that has two different tags

An order worth 10 has tags A and B. Another worth 20 has only B. A report adds the orders that have a tag other than A.

With this text in A1, the total is **30 in Excel** and **20 in DNA Calc**.

```
<r><o p='10'><x>A</x><x>B</x></o><o p='20'><x>B</x></o></r>
=SUM(FILTERXML(A1,"//o[x!='A']/@p"))
```

Excel selects both amounts. DNA Calc selects only 20. Reversing the tags of the first order still leaves it out. Asking for `not(x='A')` gives 20 in both programs. Asking for `x='A'` gives 10 in both.

A missing tag shows the other side of the same difference. For `=FILTERXML("<o>1</o>","/o[x!='A']")`, Excel finds nothing and gives `#VALUE!`. DNA Calc returns 1.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`.

In `crates/calc-func/src/catalogue/text_format.rs`, `filterxml` passes the path to `expression.evaluate`. For these orders, `!=` acts like the negation of `=` there. In Excel a single differing tag is enough.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/xml-any-tag.txt` with [these questions](xml-any-tag.txt).
