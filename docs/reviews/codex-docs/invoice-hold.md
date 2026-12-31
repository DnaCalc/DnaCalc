# Confirming a missing price clears the hold on an invoice

**Data loss and an incomplete bill.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `5af6e43007ba5f7f3a4c3191bd163c1e0278ba97`.

1. Put the released CLI on PATH in a fresh folder. Copy [missing.xlsx](cases/hold31/missing.xlsx) there and duplicate it as bill.xlsx. C2 has a FILTER with no matching price. B2:B3 are a snapshot of C2:C3 made with the Python guide's workbook assignment. B4 uses `=IFERROR(SUM(B2:B3),"Hold")` so the bill waits for all prices.
2. Run `dnacalc get bill.xlsx B2 B4 B5 C2 --json` and `dnacalc tui bill.xlsx`. Check that Supplies shows #CALC!, Due says Hold and Errors shows 1.
3. Press Right and Down to B2. Press F2 and then Enter without typing anything. Press Ctrl+S, wait for Saved and leave with Ctrl+Q.
4. Repeat get. Run `dnacalc text bill.xlsx`, `dnacalc diff bill.xlsx` and `dnacalc print bill.xlsx --out bill.pdf`. Repeat on fresh copies using the other starting files below.

| Starting file | B2 before and after | Due after Enter | Errors after Enter |
|---|---|---:|---:|
| [No matching price](cases/hold31/missing.xlsx) | #CALC! | **25** | 0 |
| [Blocked price list](cases/hold31/blocked.xlsx) | #SPILL! | **25** | 0 |
| [Division by zero](cases/hold31/division.xlsx) | #DIV/0! | Hold | 1 |
| [Missing lookup](cases/hold31/na.xlsx) | #N/A | Hold | 1 |
| [Price available](cases/hold31/sale.xlsx) | 150 | 175 | 0 |

**Observed** — In the [first](cases/hold31/missing-enter.xlsx) and [second](cases/hold31/blocked-enter.xlsx) saved bills, get now identifies B2 as text. C2 still holds the error. SUM skips B2, so the printed bill charges only the transport fee. All three formulas match in diff. F2 then Escape, or Ctrl+Z after Enter, kept the hold.

**Expected** — Confirming the unchanged price should preserve the error or warn before clearing it. The shared library guide says an error is a value readers can write to a cell. The terminal accepts those saved values on opening. Readers following the keyboard guidance in `deploy/linux/omarchy/README.md` and the F2 description in `docs/user/classic-grid.md` need to know that Enter can replace two such errors with identical-looking labels. Use Escape after inspecting a price and check the type with get. Excel behaviour is [unverified](excel-questions.md).

**Reproduction** — 2/2 fresh directories, each with a new wheel installation, [snapshot.py](cases/hold31/snapshot.py) and [enter.py](cases/hold31/enter.py) using Python 3 and pexpect. All 30 terminal sessions exited successfully. Compared all 20 pairs of saved or original files and PDF contents across runs. No Paste Values command was used.
