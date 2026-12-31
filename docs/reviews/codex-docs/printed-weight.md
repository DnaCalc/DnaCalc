# An order for €30 in the terminal prints at €30,000 in the same shell

**High for invoices.** Documentation gap in `docs/user/README.md` and `docs/guide/LINUX.md` §2 at `727c33869171a7d238b0bc2cc313a6e38e618a57`. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. Put the released CLI on PATH in a fresh directory with [book.xlsx](cases/scale22/book.xlsx). In Bash run `unset LC_ALL LC_NUMERIC` and `export LANG=de_DE.UTF-8`. Keep that shell throughout. The order weighs 1,250 grams. B3 holds the scale's kilogram reading as text `1,250`. B4 is €24 per kg.
2. Run `dnacalc tui book.xlsx`. Read B5 and the three checks below it, then quit with Ctrl+Q without editing. All four show `30,00`. [readgrid.py](cases/scale22/readgrid.py) repeats this check with Python 3 and pexpect, including explicit German and US settings.
3. Follow the Linux guide's `dnacalc print book.xlsx --out book.pdf`. Compare B5 with the checks. Run `dnacalc get book.xlsx B5 B7 B8 B9 --json` to see the stored and calculated values.
4. Run `dnacalc recalc book.xlsx --out new.xlsx`, then `dnacalc diff new.xlsx` and `dnacalc text new.xlsx`. Repeat the print and recalc commands on book.xlsx with `--locale de-DE` and different output names. Run `dnacalc diff new.xlsx --locale de-DE` on the first copy.

| Calculation | Terminal | [Default print](cases/scale22/book-crop.png) and [new.xlsx](cases/scale22/new.xlsx) | [Print with de-DE](cases/scale22/german-crop.png) |
|---|---:|---:|---:|
| B5 multiplies B3 by the price | 30 | **30,000** | 30 |
| B7 calls VALUE on B3 first | 30 | **30,000** | 30 |
| B8 uses grams divided by 1,000 | 30 | 30 | 30 |
| B9 uses NUMBERVALUE with explicit separators | 30 | 30 | 30 |

**Observed** — The terminal follows the German setting. Print, get and recalc use the comma as a thousands separator. Printing leaves the input intact. Recalc writes both inflated amounts to the new file and reports zero out of date. The default diff matches all four formulas. With de-DE it flags B5 and B7.

**Expected** — Printing immediately after inspecting an order should preserve its amount. The CLI help mentions the en-US default for workbook commands. Readers moving between the two introductory examples need to know that the terminal can use a different default in the same shell. Give both commands the same explicit locale. For imports, numeric weights or explicit separators also kept this order at €30.

**Reproduction** — 2/2 fresh CLI extractions, separate shells and newly made workbooks. [weigh.py](cases/scale22/weigh.py) uses the Python guide's de-DE setting and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Checked all six terminal readings, four PDFs, four PNGs and four saved copies. No change to the original file in either run.
