# A December cutoff shows nothing due on twelve invoices worth 7,800

**High for collections.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `416aede2009f95859df2640ae78ddcfd5d7de0b6`. This is a gap in the regional settings guidance. [Excel behaviour](excel-questions.md) is unverified.

1. In an empty directory install the wheel following `docs/guide/libraries/python.md` and run [due.py](cases/dec57/due.py) with Python 3. Use the guide’s de-DE setting. The program dates one unpaid invoice on the 24th of each month of 2028, starting at 100 and adding 100 each month. Column A holds numbers. Column C spells out the same dates with TEXT.
2. Check [the German file](cases/dec57/de-DE.xlsx) with `dnacalc get de-DE.xlsx C13 D13 E13 F13 G13 --locale de-DE --json`. D13 counts invoices through the label in C13. E13 totals them with `=SUMIFS(B2:B13,A2:A13,"<="&C13)`. F13 uses DATEVALUE(C13) in the same comparison. G13 uses A13 directly.
3. Run `dnacalc diff de-DE.xlsx --locale de-DE` and `dnacalc print de-DE.xlsx --out due.pdf --locale de-DE`. Compare April with May and November with December. Repeat with [en-GB.xlsx](cases/dec57/en-GB.xlsx) and `--locale en-GB`, choosing a new PDF name.
4. In the same directory install the npm archive from javascript.md and run [due.mjs](cases/dec57/due.mjs) with Node. In a fresh .NET 10 console project add DnaCalc.Excel from a local folder with both packages as in csharp.md. Copy in the two workbooks and use [Due.cs](cases/dec57/Due.cs) as Program.cs. Run `dotnet run`. Both programs also test direct SUMIF.

| German cutoff | Count | Due using label | Via DATEVALUE or date number |
|---|---:|---:|---:|
| 24 April 2028 | 4 | 1,000 | 1,000 |
| 24 Mai 2028 | 0 | 0 | 1,500 |
| 24 Juni 2028 | 0 | 0 | 2,100 |
| 24 Juli 2028 | 0 | 0 | 2,800 |
| 24 August 2028 | 8 | 3,600 | 3,600 |
| 24 Oktober 2028 | 0 | 0 | 5,500 |
| 24 November 2028 | 11 | 6,600 | 6,600 |
| 24 Dezember 2028 | **0** | **0** | **7,800** |

**Observed** — The December label reads back as 47111 with DATEVALUE. The preview reports no problems. Its result, the worksheet, the last calculation step, the PDF and direct SUMIF all give zero for that label. All 60 formulas pass diff. With British English every cutoff works. The underlying invoice dates stay numeric throughout.

**Expected** — Extending a cutoff by a month should keep the earlier invoices. The shared library guide describes regional settings for TEXT, VALUE and entered dates. All three handle this December label correctly. Explain that a label they understand can still match no dates in a criterion. Keep the date number for comparisons and format it for display, or convert these labels with DATEVALUE first.

**Reproduction** — 2/2 fresh installs and processes per language. Confirmed 12 PDFs and 720 matching formulas. The three languages saved identical files for each locale. In two separate runs of [year.py](cases/dec57/year.py), using every date in 2028, all 2,562 labels were accepted by entry, VALUE and DATEVALUE. COUNTIF, SUMIF and SUMIFS together returned zero for 154 German dates, 275 French, 245 Dutch and all 366 in each of Italian and Spanish. Every British and US date worked. Numeric cutoffs gave the correct sum throughout.

**C check** — After the unpack, directory and export steps in `docs/guide/libraries/c.md`, put [due.c](cases/dec57/due.c) and the two input workbooks in the unpacked directory. Run `cc due.c $(pkg-config --cflags --libs dnacalc) -o due && ./due`. In 2/2 fresh extractions, DATEVALUE gave 47111 in both regions. Passing `<=24 Dezember 2028` directly to SUMIFS gave zero in de-DE. Both `<=24 December 2028` in en-GB and `<=47111` in either region gave 7,800.
