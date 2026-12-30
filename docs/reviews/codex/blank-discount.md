# A blank discount fails a rule that admits zero

**Open · 2026-12-30 · DNA Calc**

An invoice has a discount box that allows whole percentages from 0 to 100. With Ignore blank off, `Validation.Value` rejects an empty box. A macro that fills in the price only for valid discounts saves **0 instead of 80**. An explicit zero works.

## Reproduce

Run the [discount case](cases/blank-discount.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh blank-discount
```

1. Leave A1 empty. Give it a Whole Number rule, between 0 and 100, with `IgnoreBlank = False`.
2. Start C1 at zero. If `A1.Validation.Value` returns True, write 80 times one minus the discount percentage into C1.
3. Save an XLSM copy, open it and read A1's contents, its validation result and C1. Then put 0 in A1 and read the same property.

| A1 | Ignore blank | Minimum | Expected | Observed |
|---|---|---:|---|---|
| Empty | Off | 0 | True | **False** |
| Empty | Off | 1 | False | False |
| Empty | On | 0 | True | True |
| 0 | Off | 0 | True | True |

[Microsoft describes this exact example](https://learn.microsoft.com/en-us/office/vba/api/excel.validation.value#remarks): with Ignore blank off, a blank meets the whole number rule 0 to 100 but fails 1 to 100. The repository's [recorded H1](../../../crates/calc-host/tests/fixtures/dc_6yw/dv-excel.txt#L27) starts at [1](../../../crates/calc-host/tests/fixtures/dc_6yw/make-dv.ps1#L47), so it covers the second row only. I did not run Excel. This is a read of one worksheet cell, separate from the [required-field policy for App forms](../../design/front-end/MINI_APPS.md#L55) and the [blank in a list source](excel-questions/list-blank.md).

## The file still has the right rule

Both VBA engines returned `True:False:False/True:False:0/True` on clean isolated master `402f727bf3cd8419baee6bbd8316ecd7170689eb`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, no seed. Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `discount.xlsm` for the command. In `xl/worksheets/sheet1.xml`, A1 is absent, C1 is 0 and the rule for A1 has `allowBlank="0"` with bounds 0 and 100. `IsEmpty` is True before and after reopening. Omitting the check, turning on Ignore blank or entering zero each saved 80.

In 32 further cases per backend, four differed: untouched and cleared cells under Whole Number or Decimal, starting at zero with Ignore blank off. The other 28 agreed, including a value above the maximum. On the [XLSX and XLSB twins](../../../crates/calc-doc/tests/fixtures/dc_5sr), 384 same-format saves preserved the settings, amounts and audit results. In 112 of 704 states the audit marked just this empty cell invalid despite a minimum of zero. The worksheet still calculated 80. Checked one and four workers, Automatic and Manual after Calculate, unrelated edits, entering 25, Undo and Redo.

**Hypothesis:** the [audit passes an empty cell as no input](../../../crates/calc-host/src/validation.rs#L1092-L1110). The [entry check](../../../crates/calc-host/src/validation.rs#L602-L609) then returns failure before comparing either bound. Check other numeric operators independently. I found no matching report in either tracker or the reviews.
