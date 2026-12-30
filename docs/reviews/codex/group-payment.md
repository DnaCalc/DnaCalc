# A copied drop-down replaces a formula in the receiving workbook

**Open · 2026-12-30 · DNA Calc**

Copy two worksheets together into a workbook that already has a Results sheet. The total follows **Results (2)**, the new sheet. Choosing Paid in the copied drop-down writes to **Results**, replacing an existing formula with 2. The saved total stays at 10 instead of 20.

## Change only the receiving sheet's name

Run the [paired cases](cases/group-payment.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh group-payment
```

1. Put 1 in Results!C5. On Data set B1 to `=Results!C5*10` and link a Forms drop-down listing New and Paid to `Results!$C$5`.
2. Give a second workbook one sheet with `=6*7` in C5. Call it Archive in one run and Results in the other. Copy Data and Results **together** after it. Read the three cells by tab position.
3. Select Paid (`Value = 2`) on the copied Data sheet. Read again, save an XLSX copy and reopen. Rebuild before each reading.

| When | Copied C5 | Pre-existing C5 | Copied Data!B1 |
|---|---:|---|---:|
| Before choosing, both runs | 1 | `=6*7` | 10 |
| Beside Archive, live and reopened | 2 | `=6*7` | 20 |
| Beside Results, live and reopened | **1** | **2** | **10** |

**Expected:** keep the two links together or refuse the copy. DNA Calc [specifies that sheets copied together read one another under their new names](../../../crates/calc-host/src/automation/sheets_between.rs#L80-L86). The [recorded group copy](../../../crates/calc-host-vba/tests/fixtures/sheets-between-books/excel.tsv#L236-L242) covers a formula and [chart series](../../../crates/calc-host-vba/tests/fixtures/sheets-between-books/excel.tsv#L259-L262), not a control with a name collision. No live Excel run. Unlike [reusing a tab name](reused-tab.md), no one renames either sheet after linking, and the fault also affects a control loaded from a file.

## The saved links disagree

Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `taken.xlsx` or `free.xlsx` for the command. Both files say `Results!$C$5` in `xl/ctrlProps/ctrlProp.xml` and `xl/drawings/vmlDrawing.vml`. In `taken.xlsx`, the sheets in order are Results, Data and Results (2). In `xl/worksheets/`, `sheet1.xml` now has just 2 in C5, `dnaSheet1.xml` has `'Results (2)'!C5*10` with 10, and `dnaSheet2.xml` has 1 in C5. In `free.xlsx` the formula `6*7` and its 42 survive.

Both interpreter and JIT gave the table on isolated clean master `727c33869171a7d238b0bc2cc313a6e38e618a57`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, synthetic inputs, no seed. The command reports two failures. Without B1, each backend still gave six wrong writes, six checkboxes that left the copied flag False and six lists showing 42 and Old instead of New and Sent. All 18 controls beside Archive worked. Tried Before and After, with no intermediate save, reopening the source before copying or reopening the destination before use. I found no prior report of this group copy in either tracker or the reviews.

**Hypothesis:** the [control copy](../../../crates/calc-host/src/sheet_copy.rs#L441-L450) changes [links on the control's own sheet](../../../crates/calc-host/src/sparklines.rs#L955-L975). The [second pass](../../../crates/calc-host/src/between_books.rs#L281-L349) adjusts formulas, charts and names, leaving the link to the other sheet untouched. The [selection writes to that address](../../../crates/calc-host/src/sparklines.rs#L405-L412). Check sparklines copied with their source sheet too.
