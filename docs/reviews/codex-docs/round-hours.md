# Two 2½-hour sessions cost 450 and 300 when a function takes whole hours

**High for hourly billing.** Documentation gap in the Python and C# library guides at `1f58442364ba29018e67f290ee02708e8a335cf1`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. The distinction matters when the billing rule is to round each session to the nearest hour, with half hours rounded up.

1. In a fresh folder install the release wheel as in `docs/guide/libraries/python.md`. Run [hours.py](cases/hours35/hours.py) with Python 3. Following “A function of your own”, it registers TIME_FEE with an `int` parameter and returns 150 times the hours received.
2. Compare the two sessions on rows 2 and 3. TIME supplies the start and finish. Column C uses `=24*(B2-A2)` and D checks `=C2=2.5`. Compare E, `=TIME_FEE(C2)`, with F, `=150*ROUND(C2,0)`, and G, `=TIME_FEE(ROUND(C2,0))`. H passes the hours rounded to six decimals. Check the four literal durations in A7:A10 too.
3. In a fresh .NET 10 console project install DnaCalc.Excel from the two release packages as in `csharp.md`. Put [hours.xlsx](cases/hours35/hours.xlsx) beside [Program.cs](cases/hours35/Program.cs) and run `dotnet run`. The program registers the same function with an `int` parameter and recalculates in full.
4. Read the saved results with `dnacalc text hours.xlsx` and `dnacalc text dotnet.xlsx` from linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Use text to avoid recalculating without TIME_FEE.

| Session | Displayed hours | Equals 2.5 | Fee | Worksheet ROUND | Round to whole hours first | Round to six decimals first |
|---|---:|---|---:|---:|---:|---:|
| 08:00–10:30 | 2.50 | TRUE | 450 | 450 | 450 | 300 |
| 12:00–14:30 | 2.50 | TRUE | 300 | 450 | 450 | 300 |
| Total | | | **750** | **900** | **900** | **600** |

**Observed** — C2 holds 2.5000000000000004 and C3 holds 2.499999999999999. The function receives 3 and 2 respectively. Supplying exactly 2.5 gives 2. Literal 1.5 and 3.5 give 2 and 4, while 2.6 gives 3. The conversion rounds to the nearest integer with ties going to the even neighbour. It happens before the function can inspect the original duration.

**Expected** — Equal sessions under the same rule should cost the same. The guides say parameter types convert inputs. They should explain how fractional numbers become integers. This conversion may be intentional. A reader relying on the worksheet's rounding rule should apply it explicitly in the formula before calling the function, or accept fractional hours and implement the agreed rule in the function.

**Reproduction** — 2/2 fresh installations and processes per language. The four saved files were byte-for-byte identical. All four totals survived reopening with the function registered. No dates, time zones or typed time strings are involved.

## A check for whole cases approves an order above the limit

**High for order entry.** Same libraries, guides at `531b8e983f5e5cd1b51f8c2d9ec3e008ffdf7bb3`. CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. In a fresh directory with the published wheel installed as in python.md, run [packs.py](cases/pack70/packs.py) with Python 3. PACK_FOR takes an integer, returns Hold for a fraction or a quantity outside 1–6 and otherwise charges 75 per case. Compare C, which calls it from the sheet, with F, which calls the same decorated function from Python on the same numbers.
2. In a fresh .NET 10 console project with DnaCalc.Excel as above, copy [orders.xlsx](cases/pack70/orders.xlsx) to the project folder and run `dotnet run` with [Packs.cs](cases/pack70/Packs.cs) as Program.cs. Install the local npm archive as in javascript.md and run [packs.mjs](cases/pack70/packs.mjs) with Node beside orders.xlsx.
3. Compare the saved C6 totals with `dnacalc text orders.xlsx`, then repeat for python.xlsx, cs.xlsx and [node.xlsx](cases/pack70/node.xlsx). The total should stay on hold until all four quantities are valid.

**Observed** — A2:A5 keeps 2, 1.5, 2.5 and 6.5. In Python and C# the sheet passes 2, 2, 2 and 6 to the integer function. All four orders pass, including the one over six. The invoice is **900**. A direct Python call on the last three entries returns Hold each time. JavaScript receives the original fractions and keeps the invoice on hold. All three languages accept two cases for 150.

**Expected** — Explain that even an explicit test for a fractional quantity inside the function comes too late with an integer parameter. To check the actual quantity, take a float or double as in D or test the input on the sheet as in E. These checks caught all three invalid orders. This case uses exact halves and involves no time arithmetic.

**Reproduction** — 2/2 fresh installations and processes per language. All eight saved files matched their respective CLI listings. The Python and C# workbooks were byte-identical. In 16 further trials per run in each of these two languages, 6.49 and 6.5 passed as six cases, while 6.51 failed as seven.
