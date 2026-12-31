# Apply saves an earlier loan amount over the correction on another tab

**High — a confirmed correction is lost.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. Start in a fresh folder with the released CLI on PATH. Copy [planner.xlsx](cases/loan-tabs/planner.xlsx) and [planner.json](cases/loan-tabs/planner.json) there. This is the skinning guide's Loan.xlsx after `dnacalc skin bind Loan.xlsx Principal --out named.xlsx`, with the supplied JSON embedded as its App. Inputs edits Loan!B1. Results lets you adjust the same amount by its name Principal.
2. Run `dnacalc skin validate planner.json --workbook planner.xlsx`. All five bindings pass. Copy planner.xlsx to changed.xlsx. Run `dnacalc tui changed.xlsx --app` in a 110×24 terminal.
3. Press Tab, Enter to open Results. Press Tab, type `400000` and press Tab. The field shows a star. Press Home, Enter to return to Inputs. Loan still shows 200000.
4. Press Tab three times to reach Loan. Type the corrected amount `300000`, press Tab and check the star. Press End, Shift+Tab, Enter to Apply. Press Ctrl+S, wait for Saved, then Ctrl+Q.
5. Run `dnacalc get changed.xlsx B1 B4` and `dnacalc diff changed.xlsx`. Repeat on [shared.xlsx](cases/loan-tabs/shared.xlsx) using [shared.json](cases/loan-tabs/shared.json), where both fields use the same cell anchor. Alternatively put the four starting files and [apply.py](cases/loan-tabs/apply.py) in a fresh directory and run `python3 apply.py` with pexpect installed.

| How Results addresses the loan | On returning to Inputs | Saved principal | Monthly payment |
|---|---:|---:|---:|
| [Principal](cases/loan-tabs/changed.xlsx) | 200000 | 400,000 | 2,147.29 |
| [Loan!B1](cases/loan-tabs/control.xlsx) | 400000 * | 300,000 | 1,610.46 |

**Observed** — Both edits were confirmed before Apply. The earlier draft on the hidden tab won without a conflict warning. All 35 formulas matched the saved amounts, including the overstated payment.

**Expected** — The skinning guide's “Bind cells” section distinguishes a name's anchor from the cell's anchor and says Apply writes all drafts as one change. A single cell cannot take both amounts. The App should share the draft as in the control or ask which amount to keep. Tell authors to reuse one anchor wherever the same input can be edited in a batch.

**Reproduction** — 2/2 fresh directories, independently prepared books and a new terminal session for each of the four runs. Two further pairs after removing creator metadata gave the same results. Desktop and browser unchecked.
