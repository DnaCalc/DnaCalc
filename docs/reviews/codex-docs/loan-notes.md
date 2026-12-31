# A missing Notes sheet stops a C# loan batch despite the guide’s error handler

**Dead end for batch processing.** Linux x64, .NET 10, DnaCalc and DnaCalc.Excel from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. “A workbook” and “Excel's object model” in `docs/guide/libraries/csharp.md` at `073564bf387cde6b0e2d772daeb3bdb480598a6e`.

1. In a fresh folder make a .NET 10 console project. Put both 0.3.1 NuGet packages together in a local folder and follow the C# guide to add DnaCalc.Excel. Use [Loans.cs](cases/notes48/Loans.cs) as Program.cs. Run `dotnet build`.
2. Run `dotnet run --no-build --no-restore -- book`. The program makes three loans in separate engines, each at 9.25% over 240 months. The first and third have the guide’s Notes tab. The second has no note. The program reads Notes!A1 through the workbook and catches DnaCalcException as in the missing-sheet example.
3. Run `dotnet run --no-build --no-restore -- range` and then `echo $?`. This uses `app.Range["Notes!A1"].Text` with the same handler. Compare the printed payments and the files whose names start with range.
4. Run `dotnet run --no-build --no-restore -- both`. This reads through the same Range and also handles System.Runtime.InteropServices.COMException. Compare the three payments with step 2.

| Read and handler | 250,000 | 275,000 | 300,000 | Exit |
|---|---:|---:|---:|---:|
| Workbook, DnaCalcException | 2,289.67 | 2,518.63 | 2,747.60 | 0 |
| Range, DnaCalcException | [2,289.67](cases/notes48/range-250000.xlsx) | **Stops** | Never reached | 134 |
| Range, both exceptions | 2,289.67 | [2,518.63](cases/notes48/both-275000.xlsx) | 2,747.60 | 0 |

**Observed** — The workbook reports that Notes!A1 names no cells. The Range call throws `COMException (0x800A03EC):  (1004)` without the address. Only the first quote is saved. Every payment calculates successfully if the missing note is handled.

**Expected** — The guide says a refused call throws DnaCalcException. Readers need to know that the Excel-compatible object model can throw COMException even on Linux. That may be intentional for compatibility. For this optional sheet, use the workbook lookup or handle the additional exception at the Range read. A cell error such as division by zero is a separate case.

**Reproduction** — 2/2 fresh projects with independent local package installs. Both stopped at the same loan. The CLI from linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c` confirmed all 14 saved payments with diff and print across 24 pages.
