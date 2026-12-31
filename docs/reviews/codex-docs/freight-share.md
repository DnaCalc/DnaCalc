# F4 fixes only one end of the selected range and a freight charge of 180 becomes 390

**High for allocating costs.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `92633d1ef123ff393781b1058b2d2b894e7694bd`. Tested the terminal grid. Graphical Classic unchecked.

1. Put the released CLI on PATH. In a fresh directory copy [freight.xlsx](cases/freight32/freight.xlsx) to picked.xlsx. Run `dnacalc tui picked.xlsx --locale en-US` in a 110×24 terminal. B2:B4 hold shipment weights 3, 2 and 1. B5 is the single freight charge of 180. C5 totals the shares.
2. Press Right twice and Down to C2. Type `=$B$5*B2/SUM(`. Press Left once to point at B2, then Shift+Down twice to pick B2:B4. Press F4 once, type `)` and press Enter. The first share is 90.
3. Press Up, Shift+Down twice and Ctrl+D. Alternatively open the palette with `/`, type `Fill Down` and press Enter. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc text picked.xlsx`, `dnacalc diff picked.xlsx` and `dnacalc print picked.xlsx --out picked.pdf`. Compare C5 with B5.
5. In fresh copies replace the range selection and F4 in step 2 with the literal text `$B$2:$B$4`, or type `B2`, F4, `:B4`, F4. Fill and save as before.

| How the range was fixed | C2 denominator | C4 denominator | Shares | Printed total |
|---|---|---|---|---:|
| [Pick range, F4](cases/freight32/picked.xlsx) | `SUM(B2:$B$4)` | `SUM(B4:$B$4)` | 90, 120, 180 | **390** |
| [Type dollar signs](cases/freight32/absolute.xlsx) | `SUM($B$2:$B$4)` | `SUM($B$2:$B$4)` | 90, 60, 30 | 180 |
| F4 after each endpoint | `SUM($B$2:$B$4)` | `SUM($B$2:$B$4)` | 90, 60, 30 | 180 |

**Observed** — The first share looks right. The second uses only three of the six weight units as its divisor. The last shipment gets the entire freight charge. All four formulas pass diff. Pressing F4 repeatedly on the picked range cycles only B4. With shipments across the sheet, [Ctrl+R](cases/freight32/across-pick.xlsx) gives the same 390 against [180 with both ends fixed](cases/freight32/across-fixed.xlsx).

**Expected** — Section 2 of `docs/user/classic-grid.md` says F4 on a just-picked range cycles both ends together. Section 2 of `docs/design/front-end/TERMINAL_APP.md`, linked from MAKE_A_VIEW, offers Excel's keys. The release catalogue lists F4 for references. The terminal instructions need to explain this difference and tell readers to check both endpoints before filling. In the guide's short example, starting `=SUM(` at B1, pressing Left, Shift+Down, F4, then typing `)` and pressing Enter saves [A1:$A$2](cases/freight32/range.xlsx) where the guide shows `$A$1:$A$2`. F4 on A1 alone worked.

**Reproduction** — 2/2 fresh directories for each route. To repeat with Python 3, the libraries-v0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e` and pexpect, run [freight.py](cases/freight32/freight.py), then [shares.py](cases/freight32/shares.py) for the palette or [keys.py](cases/freight32/keys.py) for keyboard fills and the short example. Checked 28 saved files, their PDFs and all 100 formula comparisons.
