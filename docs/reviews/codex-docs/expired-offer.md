# An expired offer still charges 100 instead of 150 after a full calculation

**High — an automatic workbook saves the discounted price after the deadline.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. Install the release wheel or npm package in a new folder as in `docs/guide/libraries/python.md` or `javascript.md`. Run [offer13.py](cases/offer/offer13.py) with `python3 offer13.py` or [offer13.mjs](cases/offer/offer13.mjs) with `node offer13.mjs`.
2. In a new default engine, without setting a time, the scripts use `=NOW()` in B1. Set B2 to that time plus one second, B4 to one unit and B3 to `=IF(B1<=B2,50,75)*B4`. One unit costs 50 initially.
3. Wait two seconds. Confirm the direct NOW call and the standalone formula both read later than B2. Change the quantity to two, use the guide’s Excel object model to call CalculateFull and save.
4. On the same open workbook run the workbook’s own full calculation and save a second copy. Inspect the saved results with `dnacalc text py-application.xlsx` and `dnacalc text py-workbook.xlsx`, or use the js- files. Opening in a spreadsheet may recalculate.

| Action | Time elapsed according to B1 | Charge in B3 |
|---|---:|---:|
| Initial calculation | 0 s | 50 |
| Change quantity to two after expiry | 0 s | 100 |
| [Application.CalculateFull and save](cases/offer/py-application.xlsx) | 0 s | **100** |
| [Workbook full calculation and save](cases/offer/py-workbook.xlsx) | Over 2 s | 150 |

**Observed** — The price calculation uses the new quantity with the original clock reading. B1 and the discount stay unchanged even through a full application calculation and save. Only the workbook calculation advances B1 past B2.

**Expected** — The common library guide says NOW and TODAY follow the clock unless a fixed time is supplied. Two units at 75 should cost 150 after the deadline. The guide should tell readers to call the workbook’s calculate method before relying on the current time, even when they already called CalculateFull on the application. This example uses no macros, saved inputs or time zone conversions.

**Reproduction** — 2/2 fresh folders and processes each for Python and Node. The Linux CLI confirmed both charges in every saved pair.

**C# cross-check** — Start a fresh .NET 10 console project, add DnaCalc.Excel with both release packages available as in the C# guide, and run [Offer.cs](cases/offer/Offer.cs) as Program.cs with `dotnet run`. In 2/2 projects the direct clock had passed the deadline. The application saved 100 and the workbook call saved 150.
