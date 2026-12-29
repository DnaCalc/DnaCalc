# A copied payment falls to zero when two codes differ only in case

**Open · 2026-12-29 · DNA Calc**

A copied order takes the destination's `AB` in place of `Ab`. Its payment becomes **0 instead of 75**. Changing the amount and reopening the XLSX leaves **0 instead of 94**. The same change can mark the order invalid or remove its highlight.

## Copy one order

1. In a workbook with a Data sheet, define the workbook name `PriceCode` as `="Ab"`. On Data put 75 in A1, `=IF(EXACT(PriceCode,"Ab"),A1,0)` in B1 and `=PriceCode` in C1. They show 75, 75 and Ab.
2. In another workbook define `PriceCode` as `="AB"`. Put `=PriceCode` in C1 on its first sheet. Copy Data after that sheet. Rebuild, change Data!A1 to 94 and save a copy of the destination. Reopen it and rebuild.

| Destination definition | Copied C1 | Payment on copy | After edit | Reopened | Original destination C1 |
|---|---|---:|---:|---:|---|
| `="Xy"` | Ab | 75 | 94 | 94 | Xy |
| `="Ab"` | Ab | 75 | 94 | 94 | Ab |
| `="AB"` | **AB** | **0** | **0** | **0** | AB |

**Expected:** the two meanings stay separate, just as they do with `Xy`. `PriceCode` has the same spelling in both books. The difference is in the **value** between quotes, which `EXACT` distinguishes. DNA Calc [gives the incoming sheet its own name when definitions differ](../../../crates/calc-host/src/between_books.rs#L215-L225). The [existing recording](../../../crates/calc-host-vba/tests/fixtures/sheets-between-books/excel.tsv#L133-L158) shows that arrangement for 42 and 43, not this text case. I did not run Excel.

## Run the case

```sh
bash docs/reviews/codex/cases/macros.sh price-code target/price-code
```

The [self-contained case](cases/price-code.txt) fails on both the interpreter and JIT on clean isolated DNA Calc `0f184a1ae0b19e06d6cd38d6b8bce7cacf769313`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, no random inputs. To run the first control replace both uppercase `AB` occurrences in the case with `Xy`. Making the source name local to Data also preserved both meanings.

With only A1 and a custom validation rule `=EXACT(PriceCode,"Ab")`, `Validation.Value` went from True to False. A red fill under the same condition disappeared. Both changes persisted after reopening, including when the rule read a second name defined as `=PriceCode`.

**Hypothesis:** [the definition comparison](../../../crates/calc-host/src/between_books.rs#L97-L115) uses [identifier case folding](../../../crates/calc-value/src/name_case.rs#L70-L75) on the entire expression, including its quoted constants. Check text inside longer formulas as well. Unlike [the table collision](copied-revenue.md), this needs no table or reference to another sheet. I found no prior report for these differing text constants.
