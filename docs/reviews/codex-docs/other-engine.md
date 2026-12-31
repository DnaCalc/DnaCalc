# Checking South’s account sends North’s payment to South in C#

**Data loss.** A script overwrites the other account’s payment even when each account has its own engine. Linux x64, .NET 10, DnaCalc and DnaCalc.Excel from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `56909d80981e241045f79a959738f1271cc5b022`.

1. Start a new .NET 10 console project in an empty directory. Follow `docs/guide/libraries/csharp.md` to add DnaCalc.Excel from a local folder containing both 0.3.1 packages. Use [Branch.cs](cases/branch39/Branch.cs) as Program.cs and run `dotnet run`.
2. The first trial makes two engines with one new workbook each. North owes 1,200 less 150 already paid. South owes 750 less 200. Keep North’s `Excel.Application app = north.Application()` and read A1 through it. It says North.
3. Use South’s own application to read its heading. Read A1 again through North’s original app. Use `app.Range["B2"].Value2 = 350` to correct North’s payment. Save both books separately.
4. Run `dnacalc text application-North.xlsx` and `dnacalc text application-South.xlsx` with linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Check B2 and B3 against the range, book and reverse trials. Run `dnacalc diff` on each file.

| How the script corrects Paid | North paid | North due | South paid | South due |
|---|---:|---:|---:|---:|
| North’s application after checking South | 150 | 1,050 | **350** | **400** |
| North’s Range obtained before the check | 350 | 850 | 200 | 550 |
| North’s workbook indexer | 350 | 850 | 200 | 550 |
| South’s application after checking North | **350** | **850** | 200 | 550 |

**Observed** — The same application variable reads North, then South. The write succeeds. [North](cases/branch39/application-North.xlsx) keeps its old payment and [South](cases/branch39/application-South.xlsx) loses its 200. Reversing the order sends South’s correction to North. All saved balances match their formulas. Each application was asked only for its own cells. No Activate, file lookup, copy or cross-workbook argument is involved.

**Expected** — The shared library README says two engines cannot see each other. The C# guide says the workbook is active in the application it returns. Reading a second account should leave the first application pointing at North. Readers need to know that a later Application() call can redirect an earlier variable even across independent engines. Write through the intended workbook directly or get the target Range before switching.

**Reproduction** — 2/2 fresh projects with separate local installs. All 16 saved files agreed with their corresponding PDF, diff and full recalculation in a new Python engine. With the release packages installed as in the respective language guides, [control.py](cases/branch39/control.py) and [control.mjs](cases/branch39/control.mjs) kept North active in its own application and gave 850 and 550 in 2/2 fresh installations each. Run with Python 3 and Node respectively.

**Closing the second engine** — Repeat step 1 with [Close.cs](cases/branch39/Close.cs). Let the South lookup finish and dispose of its own engine before returning to North. North’s original application now throws “the engine is closed”. North’s own book and earlier range still read 150, and a fresh call to north.Application() reads North. This happened in 2/2 projects both on the original thread and with the independent South lookup on a worker that had finished before the next read.
