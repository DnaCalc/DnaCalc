# A price correction through ActiveSheet overwrites a hidden estimate and leaves the visible price unchanged

**High — the script and the printed price disagree.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. In a fresh folder install the published wheel as in `docs/guide/libraries/python.md`. Run [price14.py](cases/hidden-price/price14.py) with `python3 price14.py`. Following “Excel's object model”, it creates two worksheets. Estimate comes first and holds 100 in B2. Approved holds 150. It activates Approved, hides Estimate, verifies Approved is active and saves.
2. Open [prices.xlsx](cases/hidden-price/prices.xlsx) with `dnacalc tui prices.xlsx`. The only tab is Approved and B2 shows 150. Quit with Ctrl+Q. Run `dnacalc text prices.xlsx` to verify Estimate is hidden.
3. Check the script’s two edits from fresh opens. One sets B2 to 175 through ActiveSheet. The other explicitly activates Approved before doing the same. For Node install the npm archive as in `javascript.md` and run [price14.mjs](cases/hidden-price/price14.mjs) with `node price14.mjs` beside prices.xlsx.
4. Run `dnacalc text py-active.xlsx` and `dnacalc text py-explicit.xlsx`. Open each in the terminal or print with `dnacalc print py-active.xlsx --out active.png --dpi 100` and repeat with the other file and a new output name.

| How B2 is selected | Hidden Estimate | Visible Approved |
|---|---:|---:|
| [ActiveSheet after opening](cases/hidden-price/py-active.xlsx) | 175 | 150 |
| [Activate Approved first](cases/hidden-price/py-explicit.xlsx) | 100 | 175 |

**Observed** — Both libraries say the active sheet is Estimate and its Visible property is 0. They accept the edit. Even the printed page is identical to the unedited original. Yet explicitly asking to activate Estimate in Python fails with error 1004. The library's own starting file contains no saved activeTab.

**Expected** — The terminal and the libraries should agree on the only visible sheet. The library guides should warn that ActiveSheet can refer to a hidden sheet on opening. Select the intended worksheet by name before writing. This happens with a single workbook and an explicit ActiveSheet object, independently of the CLI rule for addresses without sheet names.

**Reproduction** — 2/2 fresh folders, new engines for both routes in Python and Node. Eight private terminal sessions and ten PNG prints confirmed the displayed prices. The two controls in each folder had identical prints showing 175.

**C# check** — In a new .NET 10 console project with the local DnaCalc.Excel 0.3.1 package, use [Price14.cs](cases/hidden-price/Price14.cs) as Program.cs beside prices.xlsx and run `dotnet run`. The starting sheet was Estimate, visibility xlSheetHidden. Both rows of the table reproduced in 2/2 fresh projects.
