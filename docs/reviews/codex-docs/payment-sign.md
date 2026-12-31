# A narrow terminal shows a monthly outflow of 107,364.32 as positive

**High for decisions made from the App.** The stored number is intact. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guide at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. In a fresh folder with the released CLI on PATH put [flow.xlsx](cases/flow/flow.xlsx) and [flow.json](cases/flow/flow.json). This is a small adaptation of the skinning guide's loan planner. It shows the borrower's cash flow using `=PMT(B2/12,B3*12,B1)` in Loan!B4. The workbook contains the supplied page. The negative format puts the minus sign after the cents.
2. Run `dnacalc skin validate flow.json --workbook flow.xlsx` and `dnacalc get flow.xlsx 'Loan!B4' --json`. All four bindings check out. Both stored and recalculated values are negative.
3. In a terminal 64 columns wide and 24 lines high run `dnacalc tui flow.xlsx --app`. Read **Cash flow**, then press Ctrl+Q.
4. Repeat at 80 columns and the same height. Alternatively, run [widths.py](cases/flow/widths.py) with `python3 widths.py` and pexpect installed. It opens and closes an independent terminal at each width.

| Width | Cash flow |
|---|---|
| 64 | `USD 107,364.32` |
| 80 | `USD 107,364.32-` |

**Observed** — At 64 columns the field ends immediately after the cents. The terminal sends no minus sign or indication that part of the number is missing. No editing, copying or colour interpretation is involved.

**Expected** — The value part should show the cell's formatted amount as described in the skinning guide, or signal that the amount cannot fit. Section 2 of `docs/design/front-end/TERMINAL_APP.md`, linked from MAKE_A_VIEW, explains why the grid uses a marker for incomplete numbers. A reader should know that an App result can lose its sign in a narrow pane. Widen the terminal or check the underlying cell with get.

**Reproduction** — 2/2 fresh directories at each width, four independent terminal processes, all exited 0.
