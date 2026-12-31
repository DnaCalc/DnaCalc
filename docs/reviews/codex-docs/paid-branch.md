# Filtering to unpaid charges puts 430 against a branch that already paid

**High for collections.** Both remaining bills go to the wrong branches on the printed chart. The visible rows and the subtotal of 1,180 are right. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides and sample at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`. [Excel behaviour is unverified](excel-questions.md).

1. In a fresh folder put the Linux CLI on PATH. Copy [direct.xlsx](cases/debit75/direct.xlsx) to direct-filter.xlsx. Run `dnacalc print direct.xlsx --sheet Charges --out all.pdf` following section 2 of `docs/guide/LINUX.md`. The chart reads branch names from Branches and amounts from Charges. It agrees with the table. North paid 120. East owes 430 and West owes 750.
2. Run `dnacalc tui direct-filter.xlsx --locale en-US` at 126 columns by 26 rows. From A1 press Down twice and Right twice to Due in C3. Press `/`, type `Filter by Selected Cell's Value` and press Enter. Press Escape, then Ctrl+S. Wait for Saved and exit with Ctrl+Q.
3. Run `dnacalc get direct-filter.xlsx A3 B3 A4 B4 B6`, `dnacalc diff direct-filter.xlsx` and `dnacalc print direct-filter.xlsx --sheet Charges --out due.pdf`. In the [saved file](cases/debit75/direct-filter.xlsx) all four formulas match. Read the two labels above the bars.
4. Run `dnacalc set direct-filter.xlsx 'Charges!B4' 825 --out west.xlsx`. Print west.xlsx. Only West’s charge changed. The bar labelled East now says 825.
5. Repeat steps 1 to 3 with [local.xlsx](cases/debit75/local.xlsx) copied to local-filter.xlsx. Its chart gets the same names via A2:A4 on Charges, each a direct link to Branches. In Bash, `diff <(dnacalc text direct-filter.xlsx) <(dnacalc text local-filter.xlsx)` shows no difference. Use fresh PDF names for the second pair of prints.

| Names from Branches | Names via Charges |
|---|---|
| ![The table shows East 430 and West 750. The bars read North 430 and East 750.](cases/debit75/direct-filter.png) | ![The bars agree with both visible rows.](cases/debit75/local-filter.png) |

**Observed** — Filtering removes 120 from the plotted amounts but keeps North first among the three names. The chart pairs the two amounts with the first two names. Its labels are already wrong before saving in Python. The chart XML retains all three names beside two numbers. Full calculation and reopening keep both mistakes. Hide Rows on A2 has the same effect. Undo before saving restores the three correct pairs. Redo restores the error.

**Expected** — Filtering out the paid row should preserve the identities of those still owing money. If the two ranges cannot be paired, the reader needs a warning. The printing and library guides should explain that hiding or filtering only one source can separate the names from their amounts. Using the linked column on the filtered sheet kept every assignment correct.

**Reproduction** — 2/2 fresh folders, 12 terminal sessions, 32 PDFs and 128 formula matches. To recreate the files, install the wheel as in python.md and use Python 3 to run [debits.py](cases/debit75/debits.py), then [terminal.py](cases/debit75/terminal.py) with pexpect. Run [subsets.py](cases/debit75/subsets.py) for every nonempty selection of branches and six orders of the amounts. In each sweep the direct references gave 30 incorrect labels out of 72 across 24 of 42 charts. The local references gave none. All 84 subtotals matched.

**Quarterly sales** — In a fresh folder copy chart-button.xlsm from `apps/dna-calc-preview/tests/fixtures`. Run `dnacalc run chart-button.xlsm --macro Module1.ShowNextRegion --macro-level guarded --out South.xlsm`, then `python3 quarters.py` with [quarters.py](cases/debit75/quarters.py). It hides Q1 and compares the original source of the headings with a copy on Calendar. Run `dnacalc print linked.xlsm --sheet Sales --out linked.pdf` and repeat for original.xlsm. In 2/2 fresh runs the linked version printed Q1, Q2, Q3 for 11,200, 14,600 and 12,100. The sample’s own reference kept Q2, Q3, Q4.
