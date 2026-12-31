# The Budget example adds 1,380 to the total where nobody can see the charge

**High — the printed budget shows 1,200 under May although May's saved charge is 1,380.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. Put the released CLI on PATH. In a fresh folder copy [Budget.xlsx](cases/rent/Budget.xlsx) and [Separate.xlsx](cases/rent/Separate.xlsx). The empty rent cells B2 and C2 are merged in Budget only. B3 adds them. [merge8.py](cases/rent/merge8.py) can regenerate the pair with the 0.3.1 wheel.
2. Follow “Workbook files” in `docs/user/agents.md`. Run `dnacalc text Budget.xlsx`, then `dnacalc set Budget.xlsx B2 1200 C2 '=B2*1.15' --out New.xlsx --json` and `dnacalc get New.xlsx C2 --json`.
3. Run `dnacalc diff New.xlsx` and `dnacalc print New.xlsx --out New.png`. Inspect the rent row in the picture. In `dnacalc tui New.xlsx` press Down, Right, Right, then Ctrl+Q.
4. Repeat the edit and print with Separate.xlsx as input and Both.xlsx and Both.png as outputs. Compare the pictures. The two original `dnacalc text` listings are identical.

**Observed** — The write succeeds without warning. The [saved file](cases/rent/New.xlsx) keeps the merge and the formula underneath it. The read gives 1,380 for C2 both stored and calculated. Both formulas match in diff. In the terminal the selection jumps from B2 to D2. Selecting B2 reports two numbers totaling 2,580 but the row only shows 1,200.

| Merged cells | Separate cells |
|---|---|
| ![Only 1200 shown, aligned under May](cases/rent/New-crop.png) | ![April 1200, May 1380](cases/rent/Both-crop.png) |

**Expected** — The agent instructions describe set as entering cells the way a person types. The Classic Grid guide says edits inside a merge go to its first cell. A person cannot enter two separate charges in that space. The CLI should flag the conflict before accepting two values. The guide should warn that the initial text listing omits merges and the readback can confirm an amount that will be invisible on paper. Two separate cells are needed for this example.

**Reproduction** — 2/2 fresh folders, independently generated workbook pairs and terminal sessions. The cropped prints matched byte for byte across runs.
