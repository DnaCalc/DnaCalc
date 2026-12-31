# Adding two branches’ sales counts one branch twice and omits the other

**High — a consolidated total can be 50% too low or too high.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `c9239e7d044048ac07627ba47474ea29cbfec377`.

1. In a fresh folder install the released wheel or npm package as in `docs/guide/libraries/python.md` or `javascript.md`. Run [sum15.py](cases/branch-sum/sum15.py) with Python 3 or [sum15.mjs](cases/branch-sum/sum15.mjs) with Node. For C# put [Sum15.cs](cases/branch-sum/Sum15.cs) in Program.cs in a fresh .NET 10 console project with DnaCalc.Excel 0.3.1 as in `csharp.md`. Run `dotnet run`.
2. Each example makes two workbooks in one engine. North has 100 and 200 in B2:B3. South has 400 and 500 at the same addresses. Get a Range for B2:B3 from each workbook's application. Check both Value2 readings.
3. Ask North's WorksheetFunction.Sum to add the two ranges. Swap their argument order and repeat. Then give Sum the same two Value2 arrays. Repeat all three calls through South. Check both original ranges again.
4. The script writes the six results to a third book. Run `dnacalc text py-totals.xlsx` on [the saved totals](cases/branch-sum/py-totals.xlsx) or use the js or cs prefix.

| Application used for Sum | North then South | South then North | Values supplied |
|---|---:|---:|---:|
| North | 600 | 600 | 1,200 |
| South | 1,800 | 1,800 | 1,200 |

**Observed** — The same two ranges still return the correct four sales individually. In the combined calculation the result is twice the caller's sales. No warning reaches the script. Neither sheet was edited between calls. This requires no copy, activation, file lookup or macro.

**Expected** — The shared guide describes one application for the open workbooks. Adding 300 to 900 should give 1,200 from either workbook. If passing an object from a different workbook is unsupported, refuse the calculation. The guides' object model sections should warn that even a read-only calculation can use the wrong range. For a rectangular range like B2:B3, read each branch's Value2 first and pass the two arrays to Sum.

**Reproduction** — 2/2 independent installations and processes per language. All six files were byte-for-byte identical. In a Python control with the numbers in adjacent columns of one workbook, both ranges and values gave 1,200.

**C# detail** — Get each Range immediately from its own Application() call. [Delayed15.cs](cases/branch-sum/Delayed15.cs) instead keeps both application variables before obtaining either range. In 2/2 clean projects both variables then gave South's 400 and 500, so even the values control gave 1,800. Check individual readings before adding them.

## Reading last month's figures changes this month's sum

1. In fresh folders with the same release packages run [separate.py](cases/branch-sum/separate.py) with Python 3 and [separate.mjs](cases/branch-sum/separate.mjs) with Node. Repeat the South calculation, putting last month's 120 and 240 in South D2:D3 as well.
2. In one run read that range after getting North B2:B3 and before getting South B2:B3. In the other leave D2:D3 unread. Give Sum only the two B ranges. Repeat with each branch in its own engine.

**Observed** — Reading D2:D3 changes the result from 1,800 to **1,260**, South's 900 plus last month's 360. The B ranges still read 300 and 900 separately. Both argument orders give the same wrong result, even across separate engines. Passing the two Value2 arrays always gives 1,200.

**Expected** — Reading an unrelated column should have no bearing on a total. The shared guide says two engines cannot see each other. When each branch has its own engine the reader needs an explicit refusal if a range cannot be used. The different result after a read makes a check for simple doubling insufficient.

**Reproduction** — 2/2 fresh installations per language. These checks used the guides at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.
