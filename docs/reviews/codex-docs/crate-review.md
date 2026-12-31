# Selecting charges for eight crates highlights only one depot’s bill

**Confusion during review.** With the same three quantities selected, the terminal shows charges of 200, 500 or 100 depending on the active cell. The worksheet correctly totals 800. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `531b8e983f5e5cd1b51f8c2d9ec3e008ffdf7bb3`.

1. In an empty folder put the released CLI on PATH. Copy [sales.xlsx](cases/direct70/sales.xlsx) to orders.xlsx. Run `dnacalc skin catalogue --json` and find Select Direct Dependents. Run `dnacalc tui orders.xlsx --locale en-US` at 126 columns by 26 rows. Each crate costs 75 plus a 25 deposit. C and D multiply the quantity in B on their own row.
2. Press Ctrl+G, type `B2:B4` and press Enter. Check Count 3 and Sum 8. Press `/`, type `Select Direct Dependents` and press Enter. Check Count and Sum again. Press Ctrl+B to mark the selected charges in bold. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc print orders.xlsx --out orders.pdf` and `dnacalc diff orders.xlsx`. Repeat from a fresh copy, pressing Tab once after selecting B2:B4, before opening the command list. On another copy start at B4 and press Shift+Up twice to select the same range from below.
4. Repeat using Select All Dependents. To try the variations and single-cell controls, run [charges.py](cases/direct70/charges.py) with Python 3 and pexpect beside sales.xlsx.

| Active cell in B2:B4 | Direct charges selected | Status sum | Also selected by All |
|---|---|---:|---|
| [B2](cases/direct70/goDirect.xlsx) | North C2:D2 | 200 | D6 |
| [B3 after Tab](cases/direct70/nextDirect.xlsx) | South C3:D3 | 500 | D6 |
| [B4](cases/direct70/upDirect.xlsx) | West C4:D4 | 100 | D6 |

**Observed** — Each Direct result contains two cells. Select All Dependents adds the grand total while still missing the other two depots’ charges. No quantities, prices or formulas change. The middle trial prints only South’s charges in bold.

![South’s 375 and 125 alone are bold although all three quantities were selected](cases/direct70/next.png)

**Expected** — The released catalogue and `docs/guide/skinning/catalogue.json` describe starting from the selection. Six formulas refer directly to the three selected cells. If using just the active cell is intended, the terminal guide should say so and explain that Tab inside the selection changes the result. Check one depot at a time or use the whole range’s DirectDependents through the library. This case uses ordinary multiplication throughout. [Excel behaviour is unverified](excel-questions.md).

**Reproduction** — 2/2 fresh directories with 12 terminal sessions each. All 24 PDFs agreed with the saved markings and all 168 formulas matched. In both folders [sales.py](cases/direct70/sales.py) made the input with the libraries-v0.3.1 Python wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`. After full calculation `app.get("Range", "B2:B4").DirectDependents` gave C2:D4 and a sum of 800.
