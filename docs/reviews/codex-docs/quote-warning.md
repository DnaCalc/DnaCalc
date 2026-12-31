# A loan quoted 376.41 over the monthly limit still gets marked SEND

**High for checking quotes.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `32db7eddedbaaa82d24867f422fecafc1e3dbca7`.

1. In a fresh folder install the published wheel as in `docs/guide/libraries/python.md`. Run [review.py](cases/rate79/review.py) with Python 3. It uses the guide’s RATE_FOR as the maximum annual rate for a loan of 250,000 over 240 months. Column A holds scores, B the offers and C the maximum rates. D and E give the two monthly payments. F checks whether the offer exceeds the maximum.
2. Compare the check in F with the red HOLD rule on B2:B4. The script calculates in full and reads each quote’s DisplayFormat.Interior.Color. It writes HOLD for red and SEND otherwise in column G, then saves. It also tries filtering by that same red.
3. Compare the four rules below, first in the new workbook and then after opening each input in another engine with RATE_FOR registered again.
4. Run `dnacalc get py-fallback.xlsx D4 E4 F4 G4 --json` with the Linux CLI. Read **cached** for D4:F4 and **value** for G4. The separate process lacks the script’s function.

| Rule starting on B2 | 640 at 12% | 700 at 9.25% | 712 at 11.5% |
|---|---|---|---|
| [=B2>RATE_FOR(A2)](cases/rate79/direct.xlsx) | **SEND** | SEND | **SEND** |
| [=B2>IFERROR(RATE_FOR(A2),0.115)](cases/rate79/fallback.xlsx) | HOLD | SEND | **SEND** |
| [=B2>C2](cases/rate79/cell.xlsx) | HOLD | SEND | HOLD |
| [=B2>IF(A2>=700,0.0925,0.115)](cases/rate79/plain.xlsx) | HOLD | SEND | HOLD |

**Observed** — The [saved decision](cases/rate79/py-fallback.xlsx) for 712 is SEND beside TRUE, a payment of 2,666.07 and a maximum of 2,289.67. The function received all three scores during worksheet calculation and none during the three display checks. For the first two rules AutoFilter reports that the formula or its inputs are unavailable. The colour reads succeeded without that warning.

**Expected** — Both overcharges should show red or the read should explain why it cannot decide. The shared library README describes one engine holding custom functions and workbooks. The object model examples should warn that conditional formatting can miss a registered function even after a full calculation. Putting RATE_FOR in a cell and testing that cell kept both warnings. Using F directly also identifies both overcharges.

**Other languages** — Copy the four linked inputs to each fresh folder. Install the local npm package as in javascript.md and run [review.mjs](cases/rate79/review.mjs) with Node. In a new .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, use [Review.cs](cases/rate79/Review.cs) as Program.cs and run `dotnet run`. For C follow c.md through unpacking and exporting the paths. Put [review.c](cases/rate79/review.c) and the inputs in the unpacked directory. Run `cc review.c $(pkg-config --cflags --libs dnacalc) -o review && ./review`.

**Reproduction** — 2/2 fresh installations or extractions per language. Verified all 120 decisions and checked both payments independently on all 48 saved sheets. Only Python also tested filtering.

## Keeping the rule in the workbook

1. Put [named.xlsx](cases/policy79/named.xlsx) in a fresh folder. Here the workbook itself defines RATE_FOR with LAMBDA. Run `dnacalc print named.xlsx --out named.pdf`. The 11.50% offer for 712 shows HOLD, and the table of four scores gives the same maximum payments as the sheet.
2. Run `dnacalc set named.xlsx B3 712 B5 '10%' --out high.xlsx --json`. Stop rejects the rate. Run `dnacalc set named.xlsx B3 640 B5 '10%' --out low.xlsx --json` and `dnacalc print low.xlsx --out low.pdf`. The 10% offer is within the 11.50% limit and prints without HOLD.

Two fresh runs gave the expected 32 entry decisions for scores 640, 699, 700 and 712 at 9.25%, 10%, 11.5% and 12%. Each of the 16 accepted files matched all 14 formula results. No function registration was needed.
