# Writing a limit back unchanged switches to the next row

**Open · 2026-12-30 · DNA Calc**

The second order has a limit of 17. A macro reads the rule on that order and sets the same rule on it. The limit becomes the third order's 90, so the macro approves **40 instead of 0**. The changed limit and the payment survive reopening.

## Reproduce

Run the [three orders](cases/row-limit.txt) from the DnaCalc root with Rust, Bash and jq:

```sh
bash docs/reviews/codex/cases/macros.sh row-limit
```

1. Put 40 in A1:A3 and 60, 17 and 90 in B1:B3. Give A1:A3 one Whole Number rule with a maximum of `=B1`. Each row uses the cell beside it.
2. Set `v` to `Range("A2").Validation`. Read `v.Formula1` and pass it straight back in `v.Modify xlValidateWholeNumber, xlValidAlertStop, xlLessEqual, v.Formula1`. Calculate fully before and after.
3. Leave C2 at 0 unless the rule admits A2, in which case copy A2 to C2. Save an XLSM copy and reopen it.

| A2 | Maximum | Is 40 valid? | Payment |
|---|---|---|---:|
| Before | `=B2` | False | |
| Expected after Modify | `=B2` | False | 0 |
| Observed after Modify and on reopening | `=B3` | True | 40 |

A1 and A3 still read `=B1` and `=B3`. With `DNACALC_ANSWERS` set to an existing absolute directory and `DNACALC_SAVED` to `limits.xlsm`, inspect `xl/worksheets/sheet1.xml`. The remaining rule covers `A1 A3` with `B1`. The new rule covers only `A2` with `B3`. C2 holds 40.

## The result depends on which cells used to share the rule

[Modify](https://learn.microsoft.com/en-us/office/vba/api/excel.validation.modify) takes the equation for the specified range. A2 already reads `=B2`. Giving A2 its own rule from the start, or deleting just A2's rule and adding `=B2`, keeps the correct limit. No cell moved. This comparison uses DNA Calc's own read and write paths, without assuming a live Excel result.

On clean isolated master `402f727bf3cd8419baee6bbd8316ecd7170689eb`, Linux x86-64, Rust 1.94.1, en-US, automatic, no seed, both interpreter and JIT returned `=B2:False/=B3:True/=B1:True/=B3:True/40:=B3:True`. In 96 further trials per engine the 16 partial Modify calls with a relative component along the changed axis all failed. This included the second and third cells, rows and columns, `Formula1` and the upper bound `Formula2`. All 80 controls agreed: fixed references, individual rules, Delete then Add and changing just the alert title. Each trial included a save and reopen.

**Hypothesis:** the [reader](../../../crates/calc-host/src/automation/range_rules.rs#L284-L297) has already moved B1 to B2 for A2. [Modify](../../../crates/calc-host/src/automation/range_rules.rs#L429-L443) supplies B2, then [the partial edit](../../../crates/calc-host/src/automation/range_rules.rs#L322-L336) moves it again from A1 to A2. Check that inherited formulas still move once when only a message changes. The [existing protected sheet case](../../../crates/calc-host-vba/tests/fixtures/real-macros-15/RealQuestions15.bas#L86-L91) uses constants. I found no matching report in the reviews or either tracker.
