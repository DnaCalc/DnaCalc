# Adding a decimal place can drop all 215 in sales from a rate filter

**High for reports by rate.** Documentation gap in the command catalogue shipped with linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c` and in `docs/guide/skinning/catalogue.json` at `5af6e43007ba5f7f3a4c3191bd163c1e0278ba97`. Linux x64, en-US throughout. Whether the filtering matches Excel is [unverified](excel-questions.md).

1. Put the released CLI on PATH in a fresh folder. Copy [sales.xlsx](cases/rates31/sales.xlsx) to report.xlsx. Run `dnacalc tui report.xlsx --locale en-US` at 116×24. A2 and A5 both hold 0.15. Their sales are 150 and 65. B6 totals the visible sales with SUBTOTAL and B7 adds sales at 15% with SUMIF.
2. Press Down to A2. Press `/`, type `Filter by Selected Cell's Value` and press Enter. Both 15.00% rows remain. Both totals show 215. Use the same palette for the next commands.
3. Press Shift+Down once to include the other visible rate at A5. Choose **Increase Decimal**. Check that both now show 15.000%. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Reopen report.xlsx in the terminal. From A1 choose **Reapply Filter**. Save and exit as before. Run `dnacalc get report.xlsx A2 A5 B6 B7 B8 --json`, `dnacalc diff report.xlsx` and `dnacalc print report.xlsx --out report.pdf`.
5. Repeat from fresh copies. In one omit Increase Decimal. In another increase only A2 by omitting Shift+Down. For a fresh filter, increase just A2 **before** filtering, then select by A2 or by A5 in separate copies.

| Rate used to filter | Visible sales in the PDF | SUMIF at 15% |
|---|---:|---:|
| [Both originally 15.00%](cases/rates31/sales-both.xlsx), reapply unchanged | 215 | 215 |
| [Both changed to 15.000%](cases/rates31/sales-all.xlsx), before reapplying | 215 | 215 |
| [Reapply after changing both](cases/rates31/sales-none.xlsx) | **0** | 215 |
| Reapply after changing A2 alone | **65** | 215 |
| [Fresh filter from A2](cases/rates31/sales-first.xlsx), the only 15.000% | **150** | 215 |
| [Fresh filter from A5](cases/rates31/sales-last.xlsx), the only 15.00% | **65** | 215 |

**Observed** — The saved filter still asks for the characters `15.00%` after the format change. Reapplying hides all four sales. The two underlying rates are still 0.15, all three formulas pass diff and the PDF reports zero visible sales. Undo brings back 215. On the copy with three decimals throughout, choosing Clear Filter and selecting by A2 again [also restores 215](cases/rates31/sales-reset.xlsx).

**Expected** — The catalogue says the command selects rows with the cell’s value. A reader looking for all sales at 15% needs to know that even a trailing zero distinguishes two equal numbers. The guide should say that this command matches formatted labels and that Reapply can reuse a label that no longer appears. For a rate report, check with SUMIF or use a numeric criterion. The Python object model’s `AutoFilter` with 0.15 found both rows in the three cases checked.

**Reproduction** — 2/2 fresh folders. Run [rates.py](cases/rates31/rates.py) with Python 3 and the libraries-v0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e` to create sales.xlsx and [table.xlsx](cases/rates31/table.xlsx). Then run [apply.py](cases/rates31/apply.py) with pexpect and [by_rate.py](cases/rates31/by_rate.py) for the numeric check. Both the filtered range and the table gave the same results. Verified 40 terminal sessions, six numeric controls, 46 PDFs and 138 formula checks.
