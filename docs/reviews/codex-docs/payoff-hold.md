# Confirming an unchanged loan formula turns a hold into instructions to collect 3,044.77

**Data loss.** F2 followed by Enter replaces the original formula. The library explanation already quotes the new amount while the file still says Hold. Linux x64, guides at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder put the released CLI on PATH. Copy [review.xlsx](cases/quote65/review.xlsx) to enter.xlsx. Run `dnacalc text enter.xlsx`. The loan is 6,000 for six months at 12%. A2:A5 lists months 3 through 6. B2 tries that range as the last month in CUMPRINC and falls back to Hold on error. E2 says Review.
2. Run `dnacalc tui enter.xlsx` at 126×26. Press Right, Down to B2 and F2. Compare the formula with the listing. Press Enter without typing, Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get enter.xlsx B2 E2`, `dnacalc diff enter.xlsx` and `dnacalc print enter.xlsx --out enter.pdf`. Compare [the saved copy](cases/quote65/enter.xlsx) with the original. On fresh copies try Escape instead of Enter and Ctrl+Z after Enter. [keys.py](cases/quote65/keys.py) runs all three sequences with Python 3 and pexpect.
4. Follow the Python wheel guide in `docs/guide/libraries`. Run [payoff.py](cases/quote65/payoff.py) with Python 3 in an empty test folder. It creates review.xlsx, calculates it fully on reopening and prints the steps as in “How a value came about”. Compare the B2 read with the step at depth zero. Then compare keeping the formula, writing back `book.formula("B2")` and writing back the object's Range.Formula.
5. For Node install the released npm archive as in javascript.md and run [payoff.mjs](cases/quote65/payoff.mjs) beside review.xlsx. For C# put review.xlsx in a fresh .NET 10 console project, add DnaCalc.Excel from both local packages as in csharp.md, use [Payoff.cs](cases/quote65/Payoff.cs) as Program.cs and run `dotnet run`.
6. For C follow the unpack, directory and export commands from c.md. Copy review.xlsx and [payoff.c](cases/quote65/payoff.c) there. Run `cc payoff.c $(pkg-config --cflags --libs dnacalc) -o payoff && ./payoff`.

| Action | B2 as stored, end period argument | Payoff | Action on paper |
|---|---|---:|---|
| [Open, Escape or Undo](cases/quote65/review-crop.png) | A2:A5 | Hold | Review |
| [F2, Enter](cases/quote65/enter-crop.png) | _xlfn.SINGLE(A2:A5) | 3,044.77 | Collect |
| [Write back the library's displayed formula](cases/quote65/repeat.xlsx) | _xlfn.SINGLE(A2:A5) | 3,044.77 | Collect |
| Write back Range.Formula | A2:A5 | Hold | Review |

**Observed** — F2 and the four libraries show `@A2:A5` even before the edit. The steps take just the month in the same row, 3, and end at 3,044.77. Reading the actual cell immediately afterwards still gives Hold. Enter stores that single-month choice. The displayed formula is identical before and after. Column C deliberately uses A2 and gives 3,044.77 throughout. Column D uses A2:A5+0 and gives all four payoffs, ending at zero.

**Expected** — The Classic Grid guide describes F2 as starting from the authored input. The reentry check in `docs/design/workbook-fuzzer.md` requires the same formula and value after entering the displayed text. The shared library guide recommends steps to explain a cell. Those steps should account for the hold, and simply inspecting the formula should leave the decision intact. Warn readers that the shown @ can change what gets saved. Use Escape after inspection and compare the actual cell with the explanation before issuing a quote. [Excel’s handling of the range](excel-questions.md) is unverified.

**Reproduction** — 2/2 fresh directories and processes per route. All six terminal sessions exited normally. The four languages saved byte-identical changes. Verified 20 PDFs and 80 matching formulas in diff, including both decisions.
