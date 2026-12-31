# Turning an order sideways checks Red against Blue’s order instead of Red’s stock

**High for stock control.** A Stop rule allows four units more than are available and blocks a different order the shop can fill. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `1f58442364ba29018e67f290ee02708e8a335cf1`. This is a guide gap. [Excel behaviour](excel-questions.md) is unverified.

1. Put the released CLI on PATH. In a fresh folder copy [stock.xlsx](cases/stock36/stock.xlsx) to order.xlsx. Red has 6 available, Blue 20 and Gold 30. The Stop rule on B2:B4 limits whole orders to the available quantity in the next column. Each unit costs 75.
2. Run `dnacalc tui order.xlsx --locale en-US` in a 126×26 terminal. From A1 press Shift+Right four times, Shift+Down four times and Ctrl+C. Press Ctrl+Home, then Down six times to A7. Press `/`, type `Paste Transpose` and press Enter. Press Escape, Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc set order.xlsx B8 10 --out red.xlsx`, then `dnacalc get red.xlsx B8 B9 B10 E11`, `dnacalc diff red.xlsx` and `dnacalc print red.xlsx --out red.pdf`. Separately try `dnacalc set order.xlsx C8 16 --out blue.xlsx`.
4. Repeat from the original with Ctrl+V in place of Paste Transpose. Blue’s order is now B9, so use B9 instead of C8 for the second edit.

| Edit on a fresh copy | [Ordinary paste](cases/stock36/stock-down.xlsx) | [Paste Transpose](cases/stock36/stock-across.xlsx) |
|---|---|---|
| Order 10 Red, 6 available | Stop | [Accepted, −4 left, total 2,700](cases/stock36/stock-across-B8-10.xlsx) |
| Order 6 Red, 6 available | Accepted, total 2,400 | Accepted, total 2,400 |
| Order 16 Blue, 20 available | Accepted, total 2,475 | Stop |

**Observed** — The copied formula for Red’s remaining stock is correctly turned to `=B9-B8`. The validation range also turns to B8:D8, but its first maximum stays C8. That is Blue’s order of 12. Blue in turn is limited to Gold’s order of 14. The PDF shows 10 ordered against 6 available. All 14 formulas pass diff.

**Expected** — The Paste Transpose entry in `docs/guide/skinning/catalogue.json` describes swapping rows and columns. Readers need to know that a relative validation limit can still point right when the matching stock figure has moved below. Red should be limited to B9 for this layout. Check the rules separately before using a transposed template for orders. An ordinary paste kept each limit with its product.

**Reproduction** — 2/2 fresh folders and processes. [stock.py](cases/stock36/stock.py) makes the starting file and runs both layouts with Python 3, pexpect and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. A custom Stop formula also turned into `B8<=C8` and gave the same results. Checked all 28 workbooks and 16 PDF pages.

**Typing in the terminal** — I also reopened fresh copies of both layouts with `dnacalc tui`. From A1 press Down seven times and Right to B8, then enter 10. In a separate session go from B8 to the next order with Right on the transposed copy or Down on the ordinary one. Enter 16. Press Escape to dismiss any refusal, save and quit. All eight sessions across two fresh folders matched the CLI checks. A refusal kept the original 2,175.

## The printed warning also moves to the wrong product

1. Start with [short.xlsx](cases/stock36/short.xlsx). It uses a red fill instead of Stop. Red already has 10 ordered and 6 available. Follow steps 1 and 2 above. Make no further edits.
2. Run `dnacalc print order.xlsx --out across.png --dpi 110`. Repeat on another copy with Ctrl+V and name the print down.png. [warning.py](cases/stock36/warning.py) runs both tests beside stock.xlsx with Python 3 and pexpect.

**Observed** — Both copies show −4 left for Red. The [transposed copy](cases/stock36/across.xlsx) still tests `B8>C8`. It loses the warning for Red and flags Gold despite 16 left. Every formula passes diff. The ordinary copy flags Red in both places.

| Ordinary paste | Paste Transpose |
|---|---|
| ![Both red warnings mark orders of ten against six in stock](cases/stock36/down.png) | ![The lower warning marks fourteen against thirty in stock](cases/stock36/across.png) |

**Reproduction** — 2/2 fresh folders. Both pairs of prints were byte-identical between runs. Check the relative references in conditional formatting too, even when the calculated amounts agree.
