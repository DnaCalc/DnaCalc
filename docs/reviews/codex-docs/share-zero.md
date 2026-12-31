# An unavailable share price counts as zero and the statement passes its completeness check

**High — a printed total can omit a holding without any warning.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `f892b84e054faeac5a4a4eb4696c398e02beb184`.

1. In an empty folder install the published wheel following `docs/guide/libraries/python.md`. Run `python3 total.py` with [total.py](cases/hold52/total.py). It makes a separate price list and statement in each of six folders. No data service is required.
2. In close, the [price list](cases/hold52/Prices.xlsx) has 75 cash, one share valued by `=INDEX(STOCKHISTORY("MSFT",46000,46000,0,0,1),1,1)` and 65 credit. B4 totals B1:B3. Run `dnacalc get close/Prices.xlsx B2 B4 --json`. Check which cells are refused.
3. The program keeps that price list open. In a second workbook it links each line directly, including `='[Prices.xlsx]Sheet1'!B2`. B4 is `=IF(COUNT(B1:B3)=3,SUM(B1:B3),"Hold")`. B5 sums the price list range directly. B6 counts the three linked cells.
4. Run `dnacalc get close/py.xlsx B2 B4 B5 B6`, `dnacalc diff close/py.xlsx` and `dnacalc print close/py.xlsx --out statement.pdf`. Compare the [saved statement](cases/hold52/py.xlsx) with the other folders.

| Source B2 | Linked share | Count | Statement | Direct sum |
|---|---:|---:|---:|---:|
| Unavailable closing price | **0** | **3** | **140** | **140** |
| Guide’s STOCKHISTORY example alone | 0 | 3 | 140 | 140 |
| `=NA()` | #N/A | 2 | Hold | #N/A |
| Empty | 0 | 3 | 140 | 140 |
| Genuine zero | 0 | 3 | 140 | 140 |
| 150 | 150 | 3 | 290 | 290 |

**Observed** — In the first two runs the price and its total are both Unsupported in the open source. The linked share is already numeric zero before saving. The statement’s `why` gives no reason. Its saved link holds B1 and B3 but leaves out B2, exactly as for the empty cell. All six formulas pass diff. This uses no copying of returned values, source changes or closed source during calculation.

**Expected** — The user introduction says a refusal never appears as an ordinary number. The Python guide distinguishes Unsupported from an empty cell. No actual share price is needed to see that distinction disappear. A link should carry the refusal or stop the calculation. Tell readers to check the source cells directly for Unsupported before issuing a linked statement. Counting numbers in the statement or checking its saved results misses this case.

**Reproduction** — 2/2 fresh folders and processes per language. After total.py, install the local npm package as in javascript.md and run [total.mjs](cases/hold52/total.mjs) with Node. For C# use [Total.cs](cases/hold52/Total.cs) as Program.cs in a .NET 10 console project with DnaCalc.Excel 0.3.1 in the test folder and run `dotnet run`. Check js.xlsx and cs.xlsx alongside py.xlsx. All 36 PDFs, 36 external link records and 216 formula comparisons agreed.
