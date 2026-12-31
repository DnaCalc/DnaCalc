# Two unpaid invoices show zero due when the Paid column contains the word FALSE

**High for collections.** A gap in “A function of your own” in the Python, C# and JavaScript guides at `b0bf095da98eb7e12151ec911259a33ff1259d26`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. This concerns text passed to a function. The original logical values work in all three languages.

1. In a fresh folder install the local wheel following `docs/guide/libraries/python.md`. Run [dues.py](cases/flag60/dues.py) with Python 3. It puts charges of 750, 250 and 125 in A2:A4. Only the middle invoice is paid. FLAG_TEXT accepts a string and returns it unchanged. This gives [an export](cases/flag60/export.xlsx) with FALSE, TRUE and FALSE as text in C.
2. BALANCE_FOR takes an amount and a required Boolean. It returns zero for a paid invoice and the amount otherwise. Compare the total using the exported flags in D5 with the original flags in E5. F uses the worksheet's IF on the exported flags. G uses that same IF to pass a logical value to the function. H passes the text digits 1 and 0.
3. Install the local npm archive as in `javascript.md`. Next to export.xlsx run [dues.mjs](cases/flag60/dues.mjs) with Node. It registers the functions, uses `paid ? 0 : amount` and recalculates the same file in full.
4. In a new .NET 10 console project add DnaCalc.Excel as in `csharp.md` with both local packages available. Copy export.xlsx there, put [Dues.cs](cases/flag60/Dues.cs) in Program.cs and run `dotnet run`. The parameter types are string for the export and bool for the balance.
5. Check the saved totals with `dnacalc text py.xlsx`, then use node.xlsx and cs.xlsx. Use text to read the stored answers without recalculating in a process that lacks the two functions. CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

| Saved balances | Text words D5 | Logical values E5 | Worksheet IF F5 | Converted by IF G5 | Text digits H5 |
|---|---:|---:|---:|---:|---:|
| [Python](cases/flag60/py.xlsx) | #VALUE! | 875 | 875 | 875 | 875 |
| [C#](cases/flag60/cs.xlsx) | #VALUE! | 875 | 875 | 875 | 875 |
| [Node](cases/flag60/node.xlsx) | **0** | 875 | 875 | 875 | **0** |

**Observed** — Both typed functions refuse the very words produced by their string conversion. Python's engine.failure says it could not convert FALSE to a float. In JavaScript all three rows show zero. A nonempty string passes a JavaScript truth test, even when its contents are FALSE or 0.

**Expected** — The two unpaid charges still add up to 875. The shared guide promises the same answers across languages. Parameter conversion and the language's own truth test can change the result before the billing rule sees a logical value. This may be intentional. Readers need to know which flags are text. For this export, keep the logical column or use `=BALANCE_FOR(A2,IF(C2,TRUE,FALSE))` in the English worksheet. This control worked for the words. The digits need a separate numeric conversion.

**Reproduction** — 2/2 fresh directories, processes and workbooks per language. Verified all 184 saved formula results in eight files against the CLI listings and worksheet XML. Corresponding files from the two runs were byte-identical.

**Imported files without FLAG_TEXT** — Run [exports.py](cases/flag60/exports.py) with Python 3, then [exports.mjs](cases/flag60/exports.mjs) with Node in the same folder. The input now contains literal words and digits for 30 invoices. Passing the words through IF and the digits through VALUE kept the expected **3,400** due across eight regions. All eight pairs of saved workbooks were byte-identical. I checked all 992 saved formula results.
