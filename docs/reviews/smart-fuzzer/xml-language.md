# FILTERXML misses the requested language

A price list asks for the French name of a product and uses the first name if no translation is available. Excel returns **Livre**. DNA Calc returns **Book** even though the translation is present.

```
A1 = "<p><name xml:lang='en'>Book</name><name xml:lang='fr'>Livre</name></p>"
=IFERROR(FILTERXML(A1,"//name[lang('fr')]"),FILTERXML(A1,"//name[1]"))
```

The first FILTERXML returns `#VALUE!` in DNA Calc. Both programs return Livre for `//name[@xml:lang='fr']` and `//name[2]`. With `xml:lang='en-GB'` on a parent, Excel also finds its English children using `lang('en')`, skipping a child marked French. DNA Calc returns `#VALUE!`.

The small case `=FILTERXML("<x xml:lang='en'>5</x>","/x[lang('en')]")` gives **5** in Excel and `#VALUE!` in DNA Calc.

Repeated in separate workbooks on 30 December 2026. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `7633283bf`.

In `crates/calc-func/src/catalogue/text_format.rs`, `filterxml` passes the language test to `expression.evaluate`. Both an evaluation error and an empty selection give `#VALUE!` there.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/xml-language.txt` with [these questions](xml-language.txt).
