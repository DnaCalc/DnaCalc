# A full payment copied from the statement leaves 1,200 due

**High for payment entry.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.

1. Put the released CLI on PATH in a fresh folder. Copy [bill.xlsx](cases/currency29/bill.xlsx) there and make a second copy called paid.xlsx. B3 has `=B1-SUM(B2)`, B4 has `=DOLLAR(B3,2)` and B5 counts payments in B2.
2. In a 120×24 terminal with clipboard support run `dnacalc tui bill.xlsx --locale sv-SE`. Press Right and Down three times to B4, Ctrl+C and Ctrl+Q. The statement says `1 200,00 kr`.
3. Run `dnacalc tui paid.xlsx --locale sv-SE`. Press Right and Down to B2, use the terminal's own paste, press Ctrl+S, wait for Saved and quit with Ctrl+Q. [terminal.py](cases/currency29/terminal.py) repeats this in eight locales with Python 3 and pexpect, using only the text sent between private terminals.
4. Run `dnacalc get paid.xlsx B2 B3 B4 B5 --locale sv-SE --json`, `dnacalc diff paid.xlsx --locale sv-SE` and `dnacalc print paid.xlsx --locale sv-SE --out paid.pdf`. Try again with de-DE and a fresh copy.
5. For a part payment without a terminal, run `dnacalc set bill.xlsx B6 '=DOLLAR(150,2)' B7 '=VALUE(B6)' --locale sv-SE --out receipt.xlsx --json`. Use the resulting B6 text in `dnacalc set receipt.xlsx B2 '150,00 kr' --locale sv-SE --out part.xlsx --json`. Inspect with `dnacalc text part.xlsx`. Try `'kr 150,00'` and just `150` on fresh copies.

| Full payment | Saved as | Payment count | Still due |
|---|---|---:|---:|
| [Swedish](cases/currency29/sv-SE-terminal.xlsx) 1 200,00 kr | Text | 0 | **1,200** |
| Polish, Danish, Russian, Czech, Hungarian, each using its own statement | Text | 0 | **1,200** |
| Norwegian kr 1 200,00 | Number | 1 | 0 |
| [German](cases/currency29/de-DE-terminal.xlsx) 1.200,00 € | Number | 1 | 0 |

**Observed** — The Swedish print shows the same 1,200 kr under Paid and Statement. All three formulas pass diff. For the [part payment](cases/currency29/sv-SE-cli.xlsx), VALUE gives #VALUE! on DNA Calc's own output and the balance stays at 1,200. Moving kr to the front or entering just the number gives 1,050 due.

**Expected** — The shared library guide says the locale governs VALUE and entered numbers. Section 2 of `docs/design/front-end/TERMINAL_APP.md` describes the text transfer. A payment entered in the exact currency form the same locale prints should count. DOLLAR returns text by design. Readers need a warning that even VALUE and fresh entry can fail to convert it. Transfer the numeric amount and check the payment count. Exact Excel behaviour for these suffixes is [unverified](excel-questions.md).

**Reproduction** — 2/2 fresh folders with separate source and destination sessions per locale, 32 sessions in all. [receipt.py](cases/currency29/receipt.py) and [verify.mjs](cases/currency29/verify.mjs) repeat the part payment with the released packages. Python, Node and CLI agreed in both runs. Checked all 64 part-payment PDFs including numeric controls, plus both Swedish full-payment PDFs.
