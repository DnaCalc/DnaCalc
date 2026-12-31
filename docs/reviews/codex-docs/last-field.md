# The terminal says Saved but drops the last loan edit on exit

**High — a live App saves a new principal with the old rate.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guide at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. In a fresh folder with the released CLI on PATH copy [planner.xlsx](cases/last-field/planner.xlsx) to direct.xlsx. This is the skinning guide's Loan.xlsx with its loan-planner.dnapage.json embedded as a live App. It starts at 200,000 for 30 years at 5%.
2. Run `dnacalc tui direct.xlsx --app`. Press Tab to reach Loan. Type `300000`, press Tab to reach Rate and type `0.08`.
3. While the new rate is still visible, press Ctrl+S. Wait for **Saved**. Press Ctrl+Q. Run `dnacalc get direct.xlsx B1 B2 B4 --json` and `dnacalc diff direct.xlsx`.
4. Repeat on fresh copies, once pressing Enter after typing the rate, once pressing Tab. In both cases follow with Ctrl+S and Ctrl+Q. For a repeatable check, run [drafts.py](cases/last-field/drafts.py) in a fresh directory with planner.xlsx using `python3 drafts.py` and pexpect installed.

| After typing 0.08 | Principal saved | Rate saved | Monthly payment saved |
|---|---:|---:|---:|
| [Ctrl+S](cases/last-field/direct.xlsx) | 300,000 | 5% | 1,610.46 |
| [Enter, Ctrl+S](cases/last-field/enter.xlsx) | 300,000 | 8% | 2,201.29 |
| Tab, Ctrl+S | 300,000 | 8% | 2,201.29 |

**Observed** — All three runs say Saved and exit 0 without a warning about pending input. All 35 formulas match in every file. Saving directly understates the payment by 590.83 per month.

**Expected** — Section 2 of `docs/design/front-end/TERMINAL_APP.md` explains that Enter, Tab and arrows enter a value. Saving only confirmed fields may be intentional. The danger is the success message followed by a silent exit while the last edit is still pending. The guide should warn that Ctrl+S leaves the active edit out and Ctrl+Q can discard it. Press Enter and check the new result before saving. This App has no separate Apply step.

**Reproduction** — 2/2 fresh folders for each of the three sequences, six independent 110×24 terminal sessions. Both the cached and calculated payment agreed with the saved rate.
