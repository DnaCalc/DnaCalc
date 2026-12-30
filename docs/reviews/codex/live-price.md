# Copying a price sheet redirects an existing order to the copy

**Open · 2026-12-30 · DNA Calc**

An order takes its price from `rates.xlsx`. Copy the Prices tab into the order workbook to try a different price. The order now uses **75 from the trial instead of 23 from the live price list**. Its formula still says `=LivePrice`. Only the definition changed. The switch survives saving and reopening.

## Three links to one price

Run the [case](cases/live-price.txt) with Bash, Rust and jq from the DnaCalc root:

```sh
bash docs/reviews/codex/cases/macros.sh live-price
```

1. Save a workbook as `rates.xlsx` with 17 in Prices!A1. Leave it open. It has no defined names.
2. In a second workbook, link Orders!B1 directly to `='[rates.xlsx]Prices'!$A$1`. Give that same reference two names: `SheetPrice` on Orders and `LivePrice` in the workbook. Enter `=SheetPrice` in C1 and `=LivePrice` in D1.
3. Copy Prices after Orders. Change the copy, then the original. Save a copy of the order workbook as XLSX and reopen it. Rebuild at every step.

| Step | B1 direct | C1 sheet name | D1 workbook name |
|---|---:|---:|---:|
| Before copying | 17 | 17 | 17 |
| Copied | 17 | 17 | 17 |
| Copy changed to 75 | 17 | 17 | **75** |
| Original changed to 23 | 23 | 23 | **75** |
| Reopened | 23 | 23 | **75** |

**Expected:** all three links keep reading the original. Nothing moved or disappeared. No incoming name competed with either name. DNA Calc [distinguishes Copy from Move](../../../crates/calc-host/src/automation/sheets_between.rs#L80-L86): only the arriving sheets should switch their links on Copy. Orders was already there. The [Excel recording](../../../crates/calc-host-vba/tests/fixtures/sheets-between-books/excel.tsv#L7-L39) covers names that travel with a sheet, not a link that already existed at the destination. I did not run Excel.

## The link changes before the amounts differ

In a separate check I kept a direct link to B2 instead of A1. Immediately after `Worksheet.Copy`, `LivePrice.RefersTo` changed from `=[rates.xlsx]Prices!$A$1` to `=Prices!$A$1` while both prices were still 17. Adding a Prices tab and copying just A1 with `Range.Copy` preserved the full link and gave 23 after reopening.

For the saved file, set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `orders.xlsx` for the command above. In `xl/workbook.xml`, `SheetPrice` still points to `[1]Prices!$A$1` but `LivePrice` points to `Prices!$A$1`. External link 1 still names `rates.xlsx`. In `xl/worksheets/sheet1.xml`, B1, C1 and D1 store 23, 23 and 75. The added sheet has 75 in A1.

Both VBA engines reproduced this on clean isolated DNA Calc `8c25b1dd741f06bb030307e07819aa06b5cf5530`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, synthetic data, no seed.

Of 96 further trials per engine, all 16 copies of Prices with a workbook name gave the wrong price. This held with Before or After, a second name referring to the first, an existing Prices tab or a different tab name, and reopening the order workbook before copying or keeping it open. All 16 copies with a sheet name and all 32 copies of an unrelated tab kept the original link. In 32 Move controls both references correctly followed the moved cell.

**Hypothesis:** the [update for arriving sheets](../../../crates/calc-host/src/between_books.rs#L281-L301) drops the matching workbook qualifier. It [limits cells and charts to the chosen sheets](../../../crates/calc-host/src/between_books.rs#L316-L338) but [visits every workbook name](../../../crates/calc-host/src/between_books.rs#L339-L348), including ones already in use. The [copied rules case](group-limit.md) concerns an external link that should have become local on an incoming sheet. Here an existing link becomes local on a sheet that never moved. I found no matching case in either tracker, prior reviews or the [known differences](../../../crates/calc-host-vba/tests/fixtures/sheets-between-books/known.txt). Check existing limits and reports that use a workbook name too.
