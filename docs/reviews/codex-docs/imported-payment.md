# The guide’s imported PMT quotes 2.29 a month on a loan of 250,000

**High for loan decisions.** The script approves a loan that exceeds the monthly limit by 289.67. This is a documentation gap in “Functions” and “Settings” in the Python and JavaScript guides and package READMEs. The functions appear to be working as designed. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `9dfabff335557760d2d969c2a675be985edb9504`.

1. In a fresh folder install the released wheel and npm archive as in `docs/guide/libraries/python.md` and `javascript.md`. Put the release CLI on PATH. Run [loan.py](cases/terms89/loan.py) with Python 3. The guide’s PMT prints 2289.67 and the settings example prints `1.234,50 Donnerstag amd`.
2. Keep that German engine open. In its [workbook](cases/terms89/loan.xlsx), B5 shows the principal from B2 using `=TEXT(B2,"#.##0")`. Read back the statement text `250.000`. Pass it to the PMT imported in the first example and then to engine.PMT. Both calls use 9.25% over 240 months. Compare the positive payment amounts with the same worksheet calculation and with the original numeric input.
3. Run `node loan.mjs` using [loan.mjs](cases/terms89/loan.mjs) beside loan.xlsx. It repeats both guide examples and the three direct calls with the same inputs, then saves node.xlsx.
4. Run `dnacalc get node.xlsx B5 B8 B9 B10 B11 C8 C9 --locale de-DE --json`, `dnacalc diff node.xlsx --locale de-DE` and `dnacalc print node.xlsx --locale de-DE --out quote.pdf`. Repeat for loan.xlsx with a different PDF name.

![Only the imported function accepts the loan at 2.29](cases/terms89/loan-crop.png)

**Observed** — Imported VALUE reads the principal as 250. The engine’s VALUE reads 250000. Only the imported PMT using the statement text gives PASS. All six formulas match on recalculation. The first two payments were saved as numbers.

**Expected** — Readers combining these examples need to know which calls use their settings. In the wheel, functions.py keeps a default engine for the thread. In the npm package, functions.js calls its own default instance. Creating a German engine leaves the imports on US settings. Call PMT on the configured engine for regional text, or keep the principal numeric. The same distinction applies to the shared README’s Excel version example. With 2609 selected, the engine gives 31 December 9999 for DATE(10000,0,31), while imported DATE still gives #NUM!.

**Reproduction** — 2/2 fresh installations and processes per language. All four saved files were byte-identical and the four PDFs agreed. Run [settings.py](cases/terms89/settings.py) and [settings.mjs](cases/terms89/settings.mjs) for 99 principals in each of seven regions. All 594 statements with a period grouping thousands gave one thousandth of the intended principal through the imports. All 99 US controls and all 693 calls on separately configured Functions instances agreed with the numeric amounts.
