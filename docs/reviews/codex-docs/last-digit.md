# Three results change on the printed comparison even at 15 significant digits

**Confusion when checking an export.** “Processor” in `docs/user/README.md` at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597` says two answers one ULP apart “look the same at 15 digits”. This concerns the display claim. I found no evidence that either processor model is wrong.

Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, soft_x87 v0.1.0 at `9957926f22b47f46ed875f8cb815a85d557acf7f`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. In an empty folder install the two Linux wheels as in the Python guide and soft_x87 README. Run `python3 compare.py` with [compare.py](cases/print65/compare.py). It takes the 15-digit display of each result under the Intel setting and writes that text into column D for both settings. Column C has the original formula, with 14 decimal places for LN and 15 for TAN. Column E compares the two strings using TEXT and EXACT.
2. Run `dnacalc text intel.xlsx` and `dnacalc text amd.xlsx` to compare the saved reviews. In [intel.xlsx](cases/print65/intel.xlsx) all five say Match. In [amd.xlsx](cases/print65/amd.xlsx) the last three say Check. Compare the displayed values below.
3. In the same folder install both local npm archives following the JavaScript guides. Run `node compare.mjs` with [compare.mjs](cases/print65/compare.mjs). It opens the Intel file afresh under each setting and calculates in full.
4. Run `dnacalc diff intel.xlsx --cells` and `dnacalc diff amd.xlsx --cells`. Print with `dnacalc print amd.xlsx --out table.png`. These commands recalculate on the local processor, so which file matches depends on the machine. Here [the printout](cases/print65/table.png) shows the AMD results beside the Intel export.

| Formula | Intel display | AMD display | Distance in ULPs |
|---|---|---|---:|
| LN(100) | 4.60517018598809 | 4.60517018598809 | 0 |
| LN(121.78) | 4.80221613818043 | 4.80221613818043 | 1 |
| LN(1062.99) | 6.96884097095997 | 6.96884097095998 | 1 |
| LN(3598.73) | 8.18833628442570 | 8.18833628442571 | 1 |
| TAN(19.4131) | 0.631897684563452 | 0.631897684563453 | 1 |

**Observed** — Range.Text and TEXT agree throughout. The difference is visible in the result itself, before any further arithmetic. The CLI identified four one-ULP changes and three changed review labels on the Intel file. All ten formulas matched on the AMD file. Both soft_x87 packages confirmed all four logarithms at full precision for each setting.

**Expected** — Readers comparing printed or exported figures should know that one ULP can straddle a rounding boundary. The soft_x87 README’s 121.78 example does look the same at this precision. It is unsafe to assume that always holds. Choose the same processor setting on both runs when comparing the text. Desktop Excel is [unchecked](excel-questions.md).

**Reproduction** — 2/2 fresh installations and processes in each language. Both engines ran with explicit processor settings in each process. The four files for each setting were byte-identical. All eight PDFs showed the same three differences on this machine.
