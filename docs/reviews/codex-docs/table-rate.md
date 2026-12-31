# The loan comparison charges 376.41 more per month for the same score

**High for choosing a loan.** Even with the guide’s RATE_FOR registered, the comparison uses the fallback rate for every score. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `32db7eddedbaaa82d24867f422fecafc1e3dbca7`.

1. In an empty directory install the released wheel as in `docs/guide/libraries/python.md`. Run [compare.py](cases/quote78/compare.py) with Python 3. It registers RATE_FOR as in “A function of your own”. The loan is 250,000 over 240 months. B3 holds 712, B4 uses `=IFERROR(RATE_FOR(B3),0.115)` and B5 uses `=PMT(B4/12,B2,-B1)`.
2. Compare the current rate and payment with three trials. E2 and F2 refer to B4 and B5. D3:D5 holds 640, 700 and 712. The script calls Table on D2:F5 with B3 as the column input, then calculates fully. Check the scores the function received.
3. Compare F3:F5 with G3:G5, which calculates each payment directly using the same rate rule. Save and reopen in a new engine with RATE_FOR registered. Calculate fully again. Finally enter the three scores into B3 individually.
4. Repeat without IFERROR and then with the rate rule written as `=IF(B3>=700,0.0925,0.115)`. Check the saved values with `dnacalc get loan.xlsx B5 F5 G5 --json`. Read **cached**. A separate CLI process lacks the script’s function and recalculates even B5 at the fallback rate.

| Score | [Data Table with fallback](cases/quote78/loan.xlsx) | [Without fallback](cases/quote78/direct.xlsx) | [Data Table with IF](cases/quote78/plain.xlsx) | Entered in B3 and calculated per row |
|---:|---:|---:|---:|---:|
| 640 | 2,666.07 | #NAME? | 2,666.07 | 2,666.07 |
| 700 | **2,666.07** | #NAME? | 2,289.67 | 2,289.67 |
| 712 | **2,666.07** | #NAME? | 2,289.67 | 2,289.67 |

**Observed** — Table returns success. Before the individual checks the function has received 712 five times, never 640 or 700. The current loan and the table heading both give 9.25% and 2,289.67. The table row for the very same score gives 11.5% and 2,666.07. The difference survives saving, reopening and recalculating in all four languages.

**Expected** — The released `dnacalc skin catalogue --json` entry classic.data-table says the range gives the formula’s result for each input. The shared library guide puts custom functions and workbooks in the same engine. Readers need to know a Data Table can lose access to a registered function even while its heading uses it. If a trial cannot be calculated, it should say so before readers rely on an ordinary-looking fallback quote. Calculating each row separately or using IF in the model kept the right payments.

**Other languages** — Copy the three linked workbooks into each fresh folder. Install the local npm package as in javascript.md and run [compare.mjs](cases/quote78/compare.mjs) with Node. In a new .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, use [Compare.cs](cases/quote78/Compare.cs) as Program.cs and run `dotnet run`. For C follow c.md through unpacking and exporting the paths. Put [compare.c](cases/quote78/compare.c) and the workbooks in the unpacked directory and run `cc compare.c $(pkg-config --cflags --libs dnacalc) -o compare && ./compare`.

**Reproduction** — 2/2 fresh installations per language. Checked all 30 saved sheets against independent payment calculations. All ten copies of loan.xlsx were byte-identical. All 13 formula results passed diff in each of the ten IF controls.

## The Linux guide’s tax function also disappears from the comparison

1. In a fresh directory put [book.xlsx](cases/gross79/book.xlsx) beside the five files in `docs/guide/linux/first-addin`. Use the Linux CLI above. [build_orders.py](cases/gross79/build_orders.py) makes the workbook with the Python wheel. B1 holds a price of 100. B4 is six units at B2’s gross price, rounded to cents. E2 refers to B4. The Data Table in D2:E5 tries prices of 75, 100 and 120 in B1.
2. Run `bash prices.sh` with [prices.sh](cases/gross79/prices.sh). It first tries `=FIRST.GROSS(100)` as in section 4 of LINUX.md. Then it uses B1 as the argument, with and without a fallback to the net price. Column F calls FIRST.GROSS separately for each trial. The script supplies the manifest and Guarded level on every command.
3. Run `dnacalc get fallback.xlsx B4 E2 D4 E4 F4 --addin manifest.xml --macro-level guarded --json` and repeat on new-fallback.xlsx after recalc.

| Trial price | Table with FIRST.GROSS(B1) | [With fallback](cases/gross79/fallback.xlsx) | Table with B1*1.15 | FIRST.GROSS per row |
|---:|---:|---:|---:|---:|
| 75 | #NAME? | 450.00 | 517.50 | 517.50 |
| 100 | #NAME? | **600.00** | 690.00 | 690.00 |
| 120 | #NAME? | 720.00 | 828.00 | 828.00 |

The current order and table heading both give 690. The table drops all 90 of tax for that same order. With a literal 100, every trial keeps the expected constant 690. The guide should distinguish using the add-in in a cell from recalculating it in a Data Table. Calling it per row kept the tax. This happens in the saved results and get, before any printing.

**Reproduction** — 2/2 fresh folders. All 144 formula comparisons passed across the original and recalculated files, including the incorrect table results.
