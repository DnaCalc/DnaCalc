# Hiding one count moves later counts to earlier dates

A bird survey recorded 19 birds on January 7 and 23 on January 9. Hide the January 3 count and **the sparkline puts 19 on January 3 and 23 on January 7**. None of the dates changed. The same dates alongside the counts keep the right spacing.

## Move only the date range

1. Put `Count` in A1 and 8, 97, 19 and 23 in A2:A5. Insert a line sparkline over A2:A5 in F1. Leave hidden data off.
2. Put January 1, 3, 7 and 9 of 2025 in B8:B11 (45658, 45660, 45664 and 45666 in the 1900 date system). Use B8:B11 for the [sparkline date axis](../../../apps/dna-kit/src/dialogs/sparklines.rs#L199-L209).
3. Hide row 3 by hand. Undo, redo, save as XLSX and reopen. Repeat with the same dates in B2:B5 instead.

| Date range | Points after hiding 97 | Dates assigned by DNA Calc | Position of 19 across the plot |
|---|---|---|---:|
| B2:B5, also the expected pairing | 8, 19, 23 | Jan 1, 7, 9 | 75% |
| B8:B11 | 8, 19, 23 | Jan 1, 3, 7 | 33⅓% |

DNA Calc [pairs each value with its date](../../../crates/calc-host/src/sparklines.rs#L1-L6) and [places the point between the first and last date](../../../crates/calc-skin/src/workbook.rs#L1249-L1256). Removing the second observation leaves January 7 six days into the same eight-day interval. The [grid](../../../apps/dna-grid/src/sparkline.rs#L117-L137) drew the middle point at x = 23.67 instead of 44.5 in a 64 × 20 cell. The two Print Preview marks matched their respective cells. This is a check of DNA Calc's own date pairing. I did not run Excel.

## Reproduce on a clean build

Run from the DnaCalc root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh sparkline_dates_after_hide target/sparkline-review
```

The [case](cases/entry.rs#L2100-L2183) checks the original positions, hidden row, calculated subtotal of 50, both views, Undo, Redo and reopening with rebuild. It prints the dates the reopened workbook assigned to the counts. The final comparison fails on clean isolated `4c6ce7acaa25d8d3218ac0cc559089b64f1d3226`, Linux x86-64, Automatic.

In 64 further trials, hid the second or third observation in a row or column. Tested two lines or two sets of columns, shared and individual limits, new and reopened sheets. All 32 trials with dates away from the hidden band misplaced a point. All 32 aligned controls worked. With a separate date range, changing the last date to January 17 left the sparkline's dates unchanged until the observation was shown again. Turning on hidden data restored the full series. In 32 pairs saved just after hiding, the unpacked files differed only in the date reference.

## Where the dates shift

The [workbook reads the counts and dates separately](../../../crates/calc-host/src/sparklines.rs#L149-L174). Each read [skips its own hidden rows and columns](../../../crates/calc-host/src/sparklines.rs#L267-L284). The first read removes 97. The second still returns four dates. Resizing four dates to three drops January 9, regardless of which count was removed. [Scaling](../../../crates/calc-skin-host/src/sparklines.rs#L128-L132) then uses a six-day interval. The [saved date and count ranges](../../../crates/calc-doc/src/save/sparkline.rs#L78-L92) are intact. A [filter retaining the count](sparkline-filter.md) is a separate fault that needs no dates.
