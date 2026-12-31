# Closing January stops a script from updating a payment in February

**Dead end in a monthly batch.** The script gets an explicit refusal. February stays open and its payment can still be corrected. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Library guides at `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`.

1. In an empty folder install the release wheel as in `docs/guide/libraries/python.md`. Run [months.py](cases/months41/months.py) with Python 3. It creates [Jan.xlsx](cases/months41/Jan.xlsx) and [Feb.xlsx](cases/months41/Feb.xlsx), then opens them together in a new engine for each trial.
2. Following “Excel's object model”, use January’s application to get Feb.xlsx from Workbooks by name. Get the first worksheet and keep its Range for B2. Check that the sheet says Feb in A1 and the amount paid is 150.
3. Close January with `jan.close()`. Through the saved February range set Value2 to 350. Catch the error, read A1:B3 through February itself and save a copy. The amount due in B3 is the charge of 750 less B2.
4. Compare the other three trials. Leave January open, get the range from February’s own application before closing January, or get it again from February after the refusal and retry.
5. For JavaScript install the local npm archive as in `javascript.md` and run [months.mjs](cases/months41/months.mjs) with Node beside the two inputs. For C# use a fresh .NET 10 console project with the released DnaCalc.Excel package as in `csharp.md`. Put both workbooks there, use [Months.cs](cases/months41/Months.cs) as Program.cs and run `dotnet run`.

| How the script reaches February’s B2 | Result | Saved paid | Saved due |
|---|---|---:|---:|
| Through January, then close January | [“the workbook is closed”](cases/months41/py-close.xlsx) | 150 | 600 |
| Through January, keep January open | Updated | 350 | 400 |
| Through February, then close January | Updated | 350 | 400 |
| Through February after the error | [Updated](cases/months41/py-retry.xlsx) | 350 | 400 |

**Observed** — All three languages find the right file and read the right amount. Closing January makes the previously obtained February range unusable. The message gives no filename. A script that reopens February in response would be opening a second copy of a workbook it can still read, update and save.

**Expected** — The shared guide describes one application for the open workbooks. “After closing” explains what happens when the engine closes. Here the engine and the workbook holding the cell are both open. The language guides should also explain that the range depends on the workbook whose application supplied it. For a batch that closes each month as it finishes, get each range through that month’s own workbook.

**Reproduction** — 2/2 fresh installations or projects per language. Full recalculation after reopening, `dnacalc diff` and PDF output agreed for all 24 files with linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. For example, run `dnacalc print py-close.xlsx --out due.pdf` and compare with py-retry.xlsx.
