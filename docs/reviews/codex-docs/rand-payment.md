# Apply Currency Format changes a rand payment to dollars and leaves the full balance due on transfer

**High for billing.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. The command catalogue in `docs/guide/skinning/catalogue.json` at `40ddd1ca17fc219d951dcbf101d683804d859e50` and the released CLI both promise the workbook’s regional currency format.

1. Put the released CLI on PATH in a fresh folder. Run `dnacalc skin catalogue --json` and check `grid.format-currency`. Copy [en-ZA.xlsx](cases/rand46/en-ZA.xlsx) to quote.xlsx. Run `dnacalc print quote.xlsx --locale en-ZA --out before.pdf`. The guide’s PMT, a reference to it and a statement made with DOLLAR all show R2 289,67.
2. Run `dnacalc tui quote.xlsx --locale en-ZA` at 126×26. Press Right and Down three times to B4. Press `/`, type `Apply Currency Format` and press Enter. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc diff quote.xlsx --locale en-ZA` and `dnacalc print quote.xlsx --locale en-ZA --out after.pdf`. Compare B4 with B5 and B6. Repeat from the original with Ctrl+Z before saving, and again with Ctrl+Z then Ctrl+Y.
4. Open the [formatted quote](cases/rand46/en-ZA-apply.xlsx) in the same terminal and locale. Go to B4, press Ctrl+C and quit with Ctrl+Q. In a fresh copy of [receipt.xlsx](cases/rand46/receipt.xlsx) called paid.xlsx run `dnacalc tui paid.xlsx --locale en-ZA`. Press Right and Down to B2 and use the terminal’s own paste. Save and quit.
5. Run `dnacalc get paid.xlsx B2 B3 B4 --locale en-ZA` and `dnacalc print paid.xlsx --locale en-ZA --out receipt.pdf`. Repeat with the untouched quote and a fresh receipt.

| South African quote | Printed B4 | Printed B5 and B6 | Receipts counted | Still due |
|---|---|---|---:|---:|
| [Save without formatting](cases/rand46/paid-en-ZA-save.xlsx) | R2 289,67 | R2 289,67 | 1 | 0 |
| [Apply Currency Format](cases/rand46/paid-en-ZA-apply.xlsx) | $2 289,67 | R2 289,67 | 0 | **2,289.67** |

**Observed** — The command keeps regional punctuation but writes a dollar sign. Undo restores rand. Redo brings back dollars. PMT and its copy still hold the same number. In the receipt, the pasted dollar amount looks like money but is text, so SUM skips it. Under en-GB the same command changes £ to $ and the transfer misses the payment too. With en-US both transfers clear the balance. Under de-DE the command prints $2.289,67 alongside a statement for 2.289,67 €.

**Expected** — A reader choosing the regional format in a single region should be able to keep the local currency. No exchange or change of locale was requested. The catalogue should warn that this terminal command can put dollars on a local quote. Keep the original payment format here and check the receipt count after a text transfer.

**Reproduction** — 2/2 independent directories. Run [loan.py](cases/rand46/loan.py) with the published Python 0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`, then [format.py](cases/rand46/format.py) and [receipt.py](cases/rand46/receipt.py) with Python 3 and pexpect. These used private terminals and passed the exact emitted text between them. Verified 32 quote PDFs, 12 receipt PDFs and 120 matching formula checks.
