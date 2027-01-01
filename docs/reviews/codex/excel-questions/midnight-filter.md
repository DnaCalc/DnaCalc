# Does the first hour include the day's last half second?

**Answered and repaired · 2027-01-01.** [Excel for Windows lists 46022.999997 under 2026](../../findings.tsv#L252). With the [repair](https://github.com/DnaCalc/DnaCalc/commit/10a924901537fce8fc1e642bd7615022b340f7ee), DNA Calc gave 1 for the first hour of December 31, including after reopening and Reapply. The original question and measurements follow.

DNA Calc's date filter keeps a sighting at 23:59:59.741 when I select only **00 on December 31**. The visible count is 8. Filtering by the value of the midnight cell instead gives 1.

## Check in Excel for Windows

1. In a new workbook with the 1900 date system, put `Seen` and `Count` in A1:B1. Enter these numbers before formatting the dates.

   | Row | A | B |
   |---|---:|---:|
   | 2 | 46022 | 1 |
   | 3 | 46022.5 | 2 |
   | 4 | 46022.999997 | 7 |

2. Format A2:A4 as `yyyy-mm-dd hh:mm:ss.000`. In D1 enter `=SUBTOTAL(109,B2:B4)`. Check that D1 gives 10.
3. Turn on **Data > Filter** for A1:B4. In the Seen list clear Select All, expand 2025, December, 31 and select only the hour starting at midnight. Record the hours offered, visible rows and D1. Save as XLSX, reopen and choose **Reapply**. Does row 4 stay visible?
4. Repeat from the start with `46022.999994` in A4 (23:59:59.482). Please record the Excel build. Avoid F2 and Enter on these times because that can change the value.

**Prediction:** only row 2 contributes in either run, giving 1. The last sighting is nearly a day after the selected midnight. Even if its time rounds forward to January 1, that is a different date. But [Excel's F2 recording](../../../research/formula-bar-2026-12-23/README.md#findings-f2) shows that Excel can round the clock to midnight and keep the earlier day. Microsoft's [date group description](https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.spreadsheet.dategroupitem?view=openxml-2.13.1) does not say how AutoFilter handles fractional seconds. The F2 result alone cannot settle this.

## What DNA Calc does

| Last sighting, December 31 | Hours in the list | Visible rows | D1 |
|---|---|---|---:|
| 23:59:59.482 | 00, 12, 23 | 2 | 1 |
| 23:59:59.741 | 00, 12 | 2, 4 | 8 |

Run the [three-row case](../cases/entry.rs#L1824-L1890) from the DnaCalc root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh midnight_filter target/midnight-check
```

The case uses Classic's [filter command](../../../../apps/dna-grid/src/filter_menu.rs#L217-L230) through the workbook port. It checks the hidden rows and calculated subtotal after selection, Undo, Redo, XLSX reopen with rebuild and Reapply. On `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597`, Linux x86-64, automatic calculation, the last assertion fails against the prediction. No live Excel run or defect counted.

[The filter](../../../../crates/calc-host/src/filter/menu.rs#L147-L160) takes the date before rounding the time. At 86,400 seconds the clock returns to zero without changing the date. Both [the list](../../../../crates/calc-host/src/filter.rs#L1512-L1523) and [the row check](../../../../crates/calc-host/src/filter.rs#L1255-L1263) use that result. [Filter by Selected Cell's Value](../../../../crates/calc-host/src/filter.rs#L127-L144) uses the formatted text instead.

In a five-row check I added midnight and noon on January 1 with counts of 13 and 31. All eight December 31 hour-zero selections with `46022.999997` saved `dateTimeGrouping="hour" year="2025" month="12" day="31" hour="0"`, left rows 2 and 4 visible and saved 8 in D1. Selecting January 1 hour zero gave 13. Filtering by A2's value gave 1. These results held with a table or range, typed or calculated dates and formats with or without milliseconds.
