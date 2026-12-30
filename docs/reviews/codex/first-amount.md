# The second amount changes the first amount's validation result

**Open · 2026-12-30 · DNA Calc**

A macro reads `Range("A1:A2").Validation.Value` to decide whether to use A1. Changing only A2 makes it skip a valid 12. The file reopens with **0 instead of 12**. Reading A1 on its own still gives True.

## Reproduce

Run the [two amounts](cases/first-amount.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh first-amount
```

1. Put 12 in A1 and 9 in A2. Set one Whole Number rule on A1:A2 allowing 1 to 17.
2. Change A2 to 40 through `Value2`. A macro can put an invalid value in a cell. Read `Validation.Value` on the individual cells and the pair.
3. Start C1 at 0. If the pair's property returns True, put A1 in C1. Save an XLSM copy and reopen.

| A1 | A2 | A1 alone | A1:A2 expected | A1:A2 observed |
|---:|---:|---|---|---|
| 12 | 9 | True | True | True |
| 12 | 40 | True | True | **False** |

**Why True:** [Microsoft's Validation.Value remarks](https://learn.microsoft.com/en-us/office/vba/api/excel.validation.value#remarks) say that only the upper-left cell is evaluated, even with different rules. To test every cell, read each one separately. A2 alone correctly gave False. Replacing just the range reads with `Range("A1").Validation.Value` kept 12 on reopening. No live Excel run.

Both VBA engines returned `True:True/True:False:False/0:False` on clean isolated master `402f727bf3cd8419baee6bbd8316ecd7170689eb`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, no seed. Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `amounts.xlsm` for the command. `xl/worksheets/sheet1.xml` contains 12, 40 and 0 in A1, A2 and C1. The single rule still covers A1:A2 with bounds 1 and 17.

## The wrong result follows the other cell

In 48 trials per engine, all 12 with a valid first cell and an invalid last cell differed. The other 36 agreed, as did the individual checks. Tested A1:A2, A1:B1 and A1:B2, a shared rule, separate rules and a rule only on the first or last cell. The failure also occurred with no rule at all on A1.

**Hypothesis:** the [property reader](../../../crates/calc-host/src/automation/range_rules.rs#L88-L98) tests every cell with `all`. Check its cell-count refusal too. Neither input is blank, a formula or waiting for calculation as in [pending payment](pending-payment.md). The [recorded validation cases](../../../crates/calc-host/tests/fixtures/dc_6yw/make-dv.ps1#L50-L65) read single cells. I found no matching report in either tracker or the reviews.
