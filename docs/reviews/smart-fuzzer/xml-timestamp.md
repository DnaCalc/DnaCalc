# FILTERXML leaves the latest timestamp out of a report

A log records a date followed by a more precise time on the next day. Excel reports **2 January 2024 at noon** as the latest entry (45293.5). DNA Calc reports **1 January** (45292).

```
A1 = "<log><at>2024-01-01</at><at>2024-01-02T12:00:00Z</at></log>"
=MAX(FILTERXML(A1,"//at"))
```

Both programs read the first date as a number. DNA Calc returns the second as text, so MAX skips it.

The smaller case `=FILTERXML("<x>2024-01-01T12:00</x>","/x")` gives **45292.5** in Excel and the original text in DNA Calc. The same difference occurs in an attribute with seconds. With a space in place of `T` both return 45292.5. VALUE on the text with `T` gives `#VALUE!` in both.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `7633283bf`.

In `crates/calc-func/src/catalogue/text_format.rs`, `filterxml_value` returns the original text when `read_text` finds no number or date.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/xml-timestamp.txt` with [these questions](xml-timestamp.txt).
