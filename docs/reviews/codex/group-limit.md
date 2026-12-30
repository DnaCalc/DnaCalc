# Copied rules keep the original workbook's limit

**Open · 2026-12-30 · DNA Calc**

Copy an amount and its limit together. Lower the copied limit to 15. The worksheet says 40 is too much, but the amount stays green and `Validation.Value` returns True. A macro that pays only valid amounts saves **40 instead of 0**. Changing only the original workbook can switch the copy's green light off.

## Change one limit at a time

Run the [case](cases/group-limit.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh group-limit
```

1. Put 40 in Data!A1 and 50 in Results!C5. Put `=A1<=Results!$C$5` in Data!B1. Use that same expression for A1's custom Stop rule and its green fill.
2. Copy Data and Results together after Sheet1 in a new workbook. Rebuild and read the three answers on the copy after each change.
3. Start Data!C1 at zero. If `A1.Validation.Value` is True, put A1's amount in C1. Save an XLSX copy of the destination, reopen and rebuild.

| Original limit | Copied limit | Copied B1 | Validation.Value | Green fill |
|---:|---:|---|---|---|
| 50 | 50 | True | True | Yes |
| 15 | 50 | True | True | **No** |
| 50 | 15 | False | **True** | **Yes** |

On reopening, B1 was still False, validation still returned True and C1 was 40. **Expected:** the rules should follow B1 or the copy should be refused. DNA Calc [says sheets copied together read one another in the destination](../../../crates/calc-host/src/automation/sheets_between.rs#L80-L86). The [Excel recording](../../../crates/calc-host-vba/tests/fixtures/sheets-between-books/excel.tsv#L236-L271) covers a direct cell formula and rules using names, not this direct rule. No live Excel run.

For a control, insert `ThisWorkbook.Names.Add "LimitAmt", "=Results!$C$5"` after setting B1. Change just the two rules to `=A1<=LimitAmt`. All three answers then agreed after each edit and the saved payment was 0.

## The file names two different workbooks

Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `payment.xlsx` for the command. In `xl/worksheets/dnaSheet1.xml`, B1 has `A1<=Results!$C$5` with Boolean 0 and C1 has 40. Both the conditional `formula` and validation `formula1` say `A1<=[macros.xlsm]Results!$C$5`. In `dnaSheet2.xml`, C5 is 15. The control stores `A1<=LimitAmt` twice, with `LimitAmt` defined as `Results!$C$5` in `xl/workbook.xml`.

Opening the destination alone, the host reported [no current value for the custom formula](../../../crates/calc-host/src/validation.rs#L1031-L1052). The [macro check](../../../crates/calc-host/src/automation/range_rules.rs#L88-L98) returns True for an unavailable result. Direct entry refused even 14. With the name, the host marked 40 invalid and accepted 14, refusing 40 and 41. This held with one and four workers, automatic and Manual after rebuild. The macro check and typing are separate operations.

Both interpreter and JIT failed the direct case and passed the control on clean isolated master `727c33869171a7d238b0bc2cc313a6e38e618a57`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, synthetic data, no seed. In 48 further trials per backend, all 16 completed direct cases differed and all 16 completed named cases agreed. Tested the rules separately and together, with and without B1 and starting on either side of the limit. Reopening the source before copying a validation rule led to 16 explicit refusals (dc-971p). The stop on copying a sheet with validation in dc-jiaqa.2 is distinct. I found no prior report of this silent change in either tracker or the reviews.

## Both limits and the linked text box keep the external address

With `xlBetween`, set the bounds to 1 and `=Results!$C$5`. Reducing the copied upper bound from 50 to 15 still left 40 valid to the macro. The saved `formula2` names `[macros.xlsm]Results!$C$5`. Raising a lower bound from 10 to 45 with the upper bound fixed at 90 also failed. On each backend all 12 direct cases differed and all 12 named cases worked, covering whole numbers, decimals and a conditional fill, copying Before and After.

Run `bash docs/reviews/codex/cases/macros.sh group-box` for the [text box comparison](cases/group-box.txt). Link B1 and a text box on Data to the 50 in Results!C5. Copy both sheets, change the original to 92 and the copy to 15. B1 reads 15 but the box still reads 50, even after reopening. In `other.xlsx`, `xl/drawings/dnaDrawing.xml` has `textlink="[macros.xlsm]Results!$C$5"`. The control links both to Data!C5 and both show 15. Both drawings store text 50, so the saved text alone does not distinguish them. Both VBA engines reproduced the text box and payment cases again on clean `c5ae92db9d107392081215c8ee7e35312d30ba49` with the same settings.

**Hypothesis:** the first pass for [rules](../../../crates/calc-host/src/sheet_copy.rs#L339-L370) and [text links](../../../crates/calc-host/src/sheet_copy.rs#L432-L439) [adds the source workbook to references to other sheets](../../../crates/calc-host/src/between_books.rs#L117-L147). The [group pass](../../../crates/calc-host/src/between_books.rs#L281-L349) brings formulas, charts and names back to the destination but misses these links. Unlike the [copied drop-down](group-payment.md), this needs no name conflict and leaves an external link. Check conditional color scale thresholds too.
