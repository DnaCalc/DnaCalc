# A February payment is counted as due before January after changing the date system

**High — the wrong amount is available to a script and saved in the file.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `727c33869171a7d238b0bc2cc313a6e38e618a57`.

1. Install the wheel or npm archive in a fresh folder following `docs/guide/libraries/python.md` or `javascript.md`. Run [daily.py](cases/cutoff/daily.py) with Python 3 or [daily.mjs](cases/cutoff/daily.mjs) with Node. For C# use [Daily.cs](cases/cutoff/Daily.cs) as Program.cs in a new .NET 10 console project with the local DnaCalc.Excel package as in `csharp.md`. Run `dotnet run`.
2. In the first test the workbook is automatic. Put 1,200 in A2, `=DATE(2027,1,1)` in C2, `=IF(B2<C2,A2,0)` in D2 and `=YEAR(C2)` in E2. Read C2. Use the guide's application object to set ActiveWorkbook.Date1904 to true.
3. Now enter `1 Feb 2027` in B2. Calculate normally, read A2:E2 and the displayed cutoff, save and reopen in a new engine. Compare with the two controls in the script. One requests full calculation before saving. The other sets Date1904 before creating any formulas.
4. Run `dnacalc text py-late.xlsx`, `dnacalc diff py-late.xlsx --json` and `dnacalc diff py-full.xlsx --json`. For Node or C# use the js or cs prefix.
5. To see what a recipient printing the same file would get, run `dnacalc print py-late.xlsx --out payment.png --dpi 96`. Compare it with the text output in step 4.

| Calculation | B2 due | C2 cutoff as displayed | E2 year | D2 due before cutoff |
|---|---|---|---:|---:|
| [Ordinary after switch](cases/cutoff/py-late.xlsx) | 1 Feb 2027 | 2 Jan 2031 | 2027 | **1,200** |
| [Full after switch](cases/cutoff/py-full.xlsx) | 1 Feb 2027 | 1 Jan 2027 | 2027 | 0 |
| Set calendar first | 1 Feb 2027 | 1 Jan 2027 | 2027 | 0 |

**Observed** — B2 is 44957 in every saved file. Ordinary calculation keeps the previous calendar's 46388 in C2. The cutoff displays 2031 even though its own year formula gives 2027. Reopening gives 44926 and zero. The CLI correctly detects both mismatches in the saved file. It matches all three results in both controls. The CLI [print of the affected file](cases/cutoff/print.png) recalculates and shows zero. A recipient reading the stored amount still gets 1,200.

**Expected** — The shared guide says reading a cell calculates what it needs. The DATE formula still names 1 January 2027, which precedes 1 February. The due amount should be zero on the first read and on disk. The guides should tell readers to choose the workbook calendar before calculating, or request a full calculation after changing it. The payment date was entered after the change, without copying a date from another book.

**Reproduction** — 2/2 independent installations and processes per language. Verified all 18 files. Each ordinary calculation saved the same wrong figures. All 12 controls agreed.
