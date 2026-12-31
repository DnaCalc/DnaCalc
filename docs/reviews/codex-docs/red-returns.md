# Filtering on a red refund gives a positive 510 instead of −215

**High for preparing refund reports.** Two entries appear in exactly the same red. Filtering from either one drops the other. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `8ad006db4c1c975e88b0a440b8aeada693919ee8`.

1. Put the released CLI on PATH. In an empty directory copy [mix.xlsx](cases/color77/mix.xlsx) to report.xlsx. Run `dnacalc skin catalogue --json` and look up grid.filter-font-color. Run `dnacalc tui report.xlsx --colors workbook --locale en-US` in a 126×20 true-colour terminal.
2. The [unfiltered sheet](cases/color77/mix.png) has two red refunds and three ordinary sales. A7 totals visible amounts with SUBTOTAL. A8 adds all negatives with SUMIF. Press Ctrl+G, type `A4` and press Enter to reach the red (65.00).
3. Press `/`, type `Filter by Selected Cell's Font Color` and press Enter. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q. Run `dnacalc get report.xlsx A7 A8`, `dnacalc diff report.xlsx` and `dnacalc print report.xlsx --out report.pdf`.
4. Repeat with a fresh copy, starting at A2, the red (150.00). Then repeat from [font.xlsx](cases/color77/font.xlsx), [rule.xlsx](cases/color77/rule.xlsx) and [format.xlsx](cases/color77/format.xlsx). The four unfiltered PNG prints are byte-identical.
5. On another fresh copy select C2 and run `Filter by Selected Cell's Value` to select Return. Compare the resulting rows.

| [From A4 in mix](cases/color77/mix-A4.xlsx) | [From A2 in mix](cases/color77/mix-A2.xlsx) | From A2 in font |
|---|---|---|
| ![Three sales and one refund total 510](cases/color77/mix-A4.png) | ![One refund of 150](cases/color77/mix-A2.png) | ![Both refunds total minus 215](cases/color77/font-A2.png) |

**Observed** — The terminal sends RGB 255, 0, 0 for both refunds. A2 has a red font. A4 gets red from the negative section of its number format, `#,##0.00;[Red](#,##0.00)`. Filtering from A4 saves black (FF000000) in the filter style in xl/styles.xml. It hides only row 2. Filtering from A2 saves red (FFFF0000) and hides rows 3 through 6. Reapply repeats each result. Undo brings back all five amounts. Both formulas pass diff.

| Source of the two reds | Terminal from A2 | Terminal from A4 | Python AutoFilter for red | Filter on Return |
|---|---:|---:|---:|---:|
| Font and number format | −150 | **510** | −150 | −215 |
| Both number formats | 360 | 360 | 0 | −215 |
| Both fonts | −215 | −215 | −215 | −215 |
| Both conditional formatting | −215 | −215 | −215 | −215 |

**Expected** — The catalogue describes filtering to the selected cell’s font colour. Readers need to know that this includes conditional formatting but ignores red supplied by the number format. The distinction may be intentional. [Excel behaviour is unchecked](excel-questions.md). For this report use the Return label or the numeric condition `<0`. Both kept N21 and E17 in every layout.

**Reproduction** — 2/2 fresh folders per route. Install the release wheel as in `docs/guide/libraries/python.md` and run [returns.py](cases/color77/returns.py) with Python 3 to create the inputs and check DisplayFormat.Font.Color, AutoFilter for red and AutoFilter for negatives. Run [select_red.py](cases/color77/select_red.py) with pexpect beside the four inputs to verify the colours and repeat the terminal colour filters. Including the separate Return checks, verified 32 terminal sessions, 56 PDFs, hidden rows, saved criteria and 112 matching formulas.

## Sorting on the same red

1. In fresh copies of all four inputs open the terminal as above. Go to A2:C6 with Ctrl+G. A2, the first refund, is active. Choose `Put Selected Font Color On Top` from the command palette. Save and inspect the references using `dnacalc text`.
2. Repeat with Ctrl+Z before saving and then from scratch with Ctrl+Z followed by Ctrl+Y.

With explicit fonts or a conditional rule, the two refund references N21 and E17 came first. With mixed formatting or two number formats, S03 and its sale of 200 remained between them. Both red numbers still printed in red. Undo kept the original order and Redo repeated each outcome. This was consistent in two fresh folders, with 24 more terminal sessions, 24 PDFs and 48 matching formulas.
