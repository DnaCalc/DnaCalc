# A C# loan quote fails even after the insurance fee is approved

**Dead end for a reader adding an optional charge.** Guide gap in `docs/guide/libraries/csharp.md` at `1f58442364ba29018e67f290ee02708e8a335cf1`. Linux x64, .NET 10, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh directory run `dotnet new console --no-restore`. Use the two released NuGet packages as the only source and add DnaCalc.Excel as in the guide. Put [Insurance.cs](cases/covered38/Insurance.cs) in Program.cs and run `dotnet run`.
2. The program uses the guide’s 250,000 loan for 240 months at 9.25%. In “A function of your own”, try adding insurance to the payment. A blank fee means review, zero means waived. Column B takes a nullable fee (`double? fee = null`). C takes a plain double. D checks ISBLANK before calling C’s function. E checks ISBLANK before adding on the worksheet.
3. Compare rows 7–9 of [pending.xlsx](cases/covered38/pending.xlsx). Row 10 leaves out the fee argument altogether. The program then approves 125 in A7, saves [approved.xlsx](cases/covered38/approved.xlsx) and recalculates it in a new engine with the functions registered.
4. Run `dnacalc text pending.xlsx`, `dnacalc text approved.xlsx` and `dnacalc text reopened.xlsx` with linux-v0.3.0 to check the stored results.

| Insurance | Nullable B | Double C | Checked D and worksheet E |
|---|---|---|---|
| Blank | #VALUE! | 2,289.67 | Review |
| 0 | #VALUE! | 2,289.67 | 2,289.67 |
| 75 | #VALUE! | 2,364.67 | 2,364.67 |
| 125 after approval | #VALUE! | 2,414.67 | 2,414.67 |

**Observed** — Registration succeeds. The omitted argument in B10 gives Review. Every supplied fee gives #VALUE!, including plain numbers. The first full calculation reaches the nullable function just once for the four formulas. Reopening keeps all three errors.

**Expected** — The guide says that parameter types convert cell contents. A C# reader needs to know which types work before choosing how to represent a pending amount. The comment on Define in `crates/calc-hosting-ffi/dotnet/DnaCalc/Formulas.cs` lists double and omits nullable double. The limitation may be intentional. The guide should explain that a default can work for an omitted argument even when supplying a number fails. A plain double receives zero for a blank. Check the cell for a blank first to keep pending and waived fees distinct.

**Reproduction** — 2/2 fresh .NET projects with independent local installs. Checked all six saved workbooks and CLI listings.
