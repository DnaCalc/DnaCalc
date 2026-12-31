# The same goods and shipping show a selection sum of 470 or 70 before calculation

**High for someone quoting a total from the terminal.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`.

1. In a fresh directory put the released CLI on PATH. Copy [stale.xlsx](cases/selection-cost/stale.xlsx), [manual.xlsx](cases/selection-cost/manual.xlsx) and [fixed.xlsx](cases/selection-cost/fixed.xlsx). The first two are manual. The third is an automatic control. The two files starting at 125 deliberately have saved answers from the old price of 100.
2. Run `dnacalc diff stale.xlsx --cells`. It catches both old results. Open `dnacalc tui stale.xlsx` in a 132×22 terminal. Press Right, Down three times and Shift+Down to select B4:B5. Read the status line. Press F9 and read it again. Exit with Ctrl+Q.
3. Run `dnacalc tui manual.xlsx`. Press Right and Down twice to B3. Type 125 and press Enter. At B4 press Shift+Down. Compare the grid and status line with step 2 before and after F9. Save this copy with Ctrl+S and exit with Ctrl+Q.
4. Repeat step 2 on fixed.xlsx. Alternatively run [amount17.py](cases/selection-cost/amount17.py) with Python 3 and pexpect in a fresh folder with the three originals. It uses private terminals on copies.

| Route to a price of 125 | Goods and shipping displayed | Count | Sum | Sum after F9 |
|---|---|---:|---:|---:|
| Open manual file with old results | 400 and 70 | 2 | **470** | 570 |
| Type price in manual file | 400 and 70 | 1 | **70** | 570 |
| Open automatic file with old results | 500 and 70 | 2 | 570 | 570 |

**Observed** — Both manual screens say Ready and Calculate. Both show four units, price 125 and the same formula `=B2*B3`. The terminal counts the old 400 on opening and leaves it out after typing the price. Neither status line identifies the old or excluded amount. After F9 four units cost 500, plus 70 shipping.

**Expected** — Section 6 of `docs/user/classic-grid.md` excludes both file caches and stale results from current totals. The terminal introduction in `docs/user/README.md` gives no warning that the selection sum can include one and exclude the other. The two pending totals should follow a consistent rule and identify any exclusion. Tell terminal readers to press F9 before quoting a selection sum whenever Calculate appears. This checks the terminal only. The graphical grid was not tested.

**Reproduction** — 2/2 independent directories, each with three fresh sessions. All six reached 570 after F9.
