# The invoice App quotes dollars for a euro order

**High — the wrong currency appears twice in the terminal App.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. Unpack the Linux command line and put it on PATH. In a fresh folder place [rule.xlsx](cases/currency/rule.xlsx), [direct.xlsx](cases/currency/direct.xlsx) and [invoices.json](cases/currency/invoices.json). Both workbooks have the same embedded App. In rule.xlsx C2:C3 use USD unless column A says Export, when a conditional number format supplies EUR. In direct.xlsx C2 has EUR as its ordinary format.
2. Run `dnacalc skin validate invoices.json --workbook rule.xlsx`. All three bindings pass. Run `dnacalc tui rule.xlsx` in a 110×24 terminal, read Export and Local and press Ctrl+Q.
3. Run `dnacalc tui rule.xlsx --app`. Check both the individual results and the Orders table, then press Ctrl+Q. Compare with `dnacalc print rule.xlsx --out rule.png --dpi 96`.
4. Repeat with direct.xlsx. Alternatively, [show13.py](cases/currency/show13.py) runs the four sessions in private terminals with Python 3 and pexpect. To regenerate both workbooks use [currency13.py](cases/currency/currency13.py) with the libraries-v0.3.1 wheel at `acc14436`.

| Export order | Grid | App result and table | Print |
|---|---|---|---|
| Conditional currency | EUR 300.00 | **USD 300.00** | EUR 300.00 |
| Direct currency | EUR 300.00 | EUR 300.00 | EUR 300.00 |

**Observed** — In the App both orders appear to use dollars. Local correctly shows USD 150.00 everywhere. The two PNGs are identical. Both C2 formulas calculate 4 × 75 correctly. The width leaves room for both currency codes.

**Expected** — The skinning guide in `docs/guide/skinning/index.html` says a value part shows the cell’s formatted text as the worksheet shows it. The Apps introduction recommends this view for people who need results without the cells. They should see EUR 300.00 for Export. Warn authors that the terminal App can show the base number format even when the worksheet applies a different one. A direct format worked here. For a currency that changes with the order, include a separate currency field.

**Reproduction** — 2/2 independently generated pairs, eight terminal sessions, all exited 0. All four validations and prints succeeded. Desktop and browser views were not checked.
