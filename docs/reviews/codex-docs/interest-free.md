# Returning without a rate gives a borrower an interest-free loan

**High for loan quotes.** Documentation gap in “A function of your own” and the shared guide under `docs/guide/libraries` at `b0bf095da98eb7e12151ec911259a33ff1259d26`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. The score is present and numeric throughout. The rate decision is pending.

1. In a fresh folder install the local wheel as in `python.md`. Run [loan.py](cases/hold61/loan.py) with Python 3. It uses the example’s loan of 250,000 over 240 months. RATE_FOR gives 9.25% at 712 and 11.5% at 630. For scores from 680 up to 700 exclusive it returns None pending review. Run [nothing.py](cases/hold61/nothing.py) to try a plain `return` instead.
2. Inspect row 6 of [loan.xlsx](cases/hold61/loan.xlsx) for score 690. B6 calls RATE_FOR. D6 only quotes the payment if ISNUMBER accepts B6. E6 tests the function result directly. F6 uses a second function that returns #N/A while waiting. G6 catches errors in PMT using the stored rate. Compare with a real zero rate in row 8 and an empty rate cell in row 9.
3. With the local npm package from `javascript.md`, run [nothing.mjs](cases/hold61/nothing.mjs) and [loan.mjs](cases/hold61/loan.mjs) with Node beside loan.xlsx. These try a bare return, null and undefined. In a fresh .NET 10 console project with both local packages available, add DnaCalc.Excel as in `csharp.md`. Copy loan.xlsx there, put [Loan.cs](cases/hold61/Loan.cs) in Program.cs and run `dotnet run`.
4. In the unpacked C release, set the environment variables from `c.md`. Put loan.xlsx and [rate.c](cases/hold61/rate.c) there. Run `cc rate.c $(pkg-config --cflags --libs dnacalc) -o rate && ./rate`. It tries the loan.c example’s early return without calling dna_answer, then an explicit empty answer and an error.
5. Run `dnacalc text loan.xlsx` and repeat on the outputs, including bare-py.xlsx, bare-js.xlsx, cs-null.xlsx, silent.xlsx and blank.xlsx. Use text to inspect the saved values since a separate CLI calculation lacks the two registered functions. CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

| What the function returns at 690 | Rate B6 | ISNUMBER C6 | Payment D6 | Inline check E6 | IFERROR G6 |
|---|---|---|---:|---|---:|
| Python or JavaScript bare return | 0 | TRUE | **1,041.67** | Review | **1,041.67** |
| Python None, JS null or undefined, C# null or DnaCalcEmpty, C dna_empty() | 0 | TRUE | **1,041.67** | Review | **1,041.67** |
| [C bare return](cases/hold61/silent.xlsx) | #VALUE! | FALSE | Review | Review | Review |
| [C error](cases/hold61/error.xlsx) | #N/A | FALSE | Review | Review | Review |

**Observed** — For the interest-free quotes, ISBLANK on RATE_FOR(A6) gives TRUE in H10. ISBLANK on B6 gives FALSE in H6. The rate cell now holds a number indistinguishable from the deliberate zero in B8. No error reaches IFERROR. The empty B9 keeps D9 at Review. Changing the score to [712](cases/hold61/approved.xlsx) gives 2,289.67 in all four payment columns.

**Expected** — The shared guide calls the C headers the contract. The comment above dna_define in dnacalc_formulas.h says a call that answers nothing gives #VALUE!. That works in C. A plain return in Python or JavaScript supplies an empty value to the engine. Once the formula occupies its own cell, that becomes numeric zero. This conversion may be intentional. The guides should explain the distinction before readers use an empty return to withhold a quote. Returning #N/A explicitly and handling it as Review in F6 worked in every language.

**Reproduction** — 2/2 fresh folders and processes per language. Verified all 896 saved formula results across 32 files against worksheet XML and CLI listings. The Python and Node bare returns, both C# variants and the explicit C empty answer produced byte-identical workbooks.
