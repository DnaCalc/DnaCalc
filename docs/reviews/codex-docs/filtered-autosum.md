# AutoSum gives both branches the full sales total on separate filtered reports

**High — a printed North report overstates sales by 200.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`.

1. Put the released CLI on PATH. In an empty folder copy [north.xlsx](cases/filtered-sales/north.xlsx) to proposed.xlsx. Run `dnacalc tui proposed.xlsx`. Table1 covers A1:B4. Only North’s 150 and 65 show under Sales. B5 beside Total is empty.
2. Press Right and then Down three times to B5. Press Alt+= for AutoSum. Note the proposed formula, press Enter to accept it, then Ctrl+S. Wait for Saved and press Ctrl+Q.
3. Run `dnacalc get proposed.xlsx B5 --json`, `dnacalc diff proposed.xlsx` and `dnacalc print proposed.xlsx --out proposed.png`. Compare the visible sales in the print with the total.
4. Repeat from [south.xlsx](cases/filtered-sales/south.xlsx) with two Down presses and from [all.xlsx](cases/filtered-sales/all.xlsx) with four. On a fresh North copy type `=SUBTOTAL(9,B2:B4)` at B5 instead of using AutoSum. Alternatively place [total16.py](cases/filtered-sales/total16.py) beside the three originals and run `python3 total16.py` with pexpect installed.

| Table filter | Sales printed | Formula accepted in B5 | Total printed |
|---|---|---|---:|
| [North](cases/filtered-sales/proposed-crop.png) | 150 and 65 | SUM(B2:B4) | **415** |
| [South](cases/filtered-sales/other-crop.png) | 200 | SUM(B2:B4) | **415** |
| None | 150, 200 and 65 | SUM(B2:B4) | 415 |
| [North, typed formula](cases/filtered-sales/visible-crop.png) | 150 and 65 | SUBTOTAL(9,B2:B4) | 215 |

**Observed** — The terminal proposes the same ordinary sum in all three cases. [The saved North report](cases/filtered-sales/proposed.xlsx) and [the control](cases/filtered-sales/visible.xlsx) both pass diff. The printer correctly omits the filtered rows. It has no way to show why 150 plus 65 appears to be 415.

**Expected** — The project's Classic description in `docs/design/front-end/book/04-classic.md` describes Alt+= as proposing SUM or a filtered SUBTOTAL. The Omarchy README and terminal guide offer Excel's keys. Readers preparing a filtered report should be told the terminal proposes SUM even directly below a filtered table. For branch totals, enter SUBTOTAL explicitly and compare with the visible figures before printing. The issue is the suggested formula. SUM itself includes every row as expected. I did not check Excel or the graphical grid.

**Reproduction** — 2/2 fresh directories, each with three independently generated tables, four new terminal sessions at 110×24 and four prints. The unfiltered and typed controls passed both times.
