# FILTERXML misses a quantity above a limit when it comes second

A report totals orders that have any quantity above 3. The first order has quantities 1 and 5. With this text in A1, the total is **30 in Excel** and **20 in DNA Calc**.

```
<r><o p='10'><x>1</x><x>5</x></o><o p='20'><x>6</x></o></r>
=SUM(FILTERXML(A1,"//o[x>3]/@p"))
```

Put 5 before 1 and both totals are 30. Writing `3<x` also misses the later 5. Both programs return 10 for `x=5` and 20 for `x[1]>3`, which explicitly tests just the first quantity.

With only the first order, `=FILTERXML("<o p='1'><x>1</x><x>5</x></o>","/o[x>3]/@p")` gives **1 in Excel** and **`#VALUE!` in DNA Calc**.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`.

In `crates/calc-func/src/catalogue/text_format.rs`, `filterxml` selects orders through `expression.evaluate`. The comparison here behaves as if it reads just the first quantity. All quantities are single digits.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/xml-later-value.txt` with [these questions](xml-later-value.txt).
