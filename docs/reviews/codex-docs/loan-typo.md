# A mistyped loan amount replaces the locked payment formula

**Data loss.** A script can destroy a calculated field that the terminal keeps intact. Linux x64, CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`.

1. In a fresh folder put the released CLI on PATH and copy [loan.xlsx](cases/loan-typo/loan.xlsx) there. This is the Python guide's loan with annual cost added in B5. Sheet protection is on without a password. The three inputs B1:B3 are unlocked. The two results B4:B5 are locked.
2. Run `dnacalc diff loan.xlsx` and `dnacalc tui loan.xlsx`. To simulate mistaking the payment for the amount, press Right and Down three times to B4, type `275000` and press Enter. Read the message, press Escape, then Ctrl+Q.
3. Repeat the same typo using section 2 of `docs/guide/LINUX.md`. Run `dnacalc set loan.xlsx B4 275000 --out quote.xlsx --json`, then `dnacalc get quote.xlsx B1 B4 B5 --json` and `dnacalc diff quote.xlsx`.
4. From the original, use the intended input with `dnacalc set loan.xlsx B1 275000 --out amount.xlsx --json`. Check B1, B4 and B5 as before. Also try this B1 edit in the terminal on a copy and save with Ctrl+S.
5. Try a later revision of the mistaken quote with `dnacalc set quote.xlsx B1 300000 --out revision.xlsx --json` and `dnacalc text revision.xlsx`.

| Result | Amount B1 | Payment B4 | Annual cost B5 | Formulas matched by diff |
|---|---:|---:|---:|---:|
| Original and terminal after refusal | 250,000 | 2,289.67 | 27,476.01 | 2 of 2 |
| [CLI typo](cases/loan-typo/quote.xlsx) | 250,000 | **275,000.00** | **3,300,000.00** | 1 of 1 |
| [Intended edit](cases/loan-typo/amount.xlsx) | 275,000 | 2,518.63 | 30,223.61 | 2 of 2 |
| Later revision of the mistaken quote | 300,000 | 275,000.00 | 3,300,000.00 | 1 of 1 |

**Observed** — The terminal says the cell is on a protected sheet and keeps PMT. The CLI exits 0, reports B4 as a literal and saves the file with protection still on. The remaining formula multiplies that literal by 12. Changing the principal later has no effect on either result.

**Expected** — The agent guide's Rules describe set as entering what a person types. The shared library guide and C header make the same promise about entry. Readers should expect the same refusal on a locked formula as in the terminal. The guides should warn that these entry calls can replace the formula. Check the intended input address and confirm that the payment still contains PMT before accepting a revised file. A successful diff checks only the formulas that remain.

## Library checks

1. In fresh folders install the released packages as in `docs/guide/libraries/`. Run [payment18.py](cases/loan-typo/payment18.py) with Python 3 to make loan.xlsx and test the three edits. Run [payment18.mjs](cases/loan-typo/payment18.mjs) with Node beside loan.xlsx.
2. In a new .NET 10 console project with the released DnaCalc.Excel package, put [Payment18.cs](cases/loan-typo/Payment18.cs) in Program.cs, copy loan.xlsx alongside and run `dotnet run`.
3. In the unpacked C package with both environment variables set as in c.md, put [payment18.c](cases/loan-typo/payment18.c) and the supplied loan.xlsx beside the examples directory. Run `cc payment18.c $(pkg-config --cflags --libs dnacalc) -o payment && ./payment`. Check each output with `dnacalc diff`.

In all four languages the ordinary numeric setter refuses the typo and retains PMT. The text entry call saves the same wrong quote as the CLI. Entry into B1 works in all four. The C statuses are 2, 0 and 0 in that order.

**Reproduction** — 2/2 fresh directories and newly generated loans for each route. Four terminal sessions exited normally. Checked the saved formulas, annual costs and sheet protection in the worksheet XML as well as the CLI comparisons.

## Even the ordinary setter replaces the locked payment when given a formula

**Data loss with a clean formula check.** Same releases. Library guides at `073564bf387cde6b0e2d772daeb3bdb480598a6e`.

1. In a fresh folder with [loan.xlsx](cases/loan-typo/loan.xlsx) use the same setup as above. Run [quote.py](cases/quote48/quote.py) with Python 3, [quote.mjs](cases/quote48/quote.mjs) with Node or [Quote.cs](cases/quote48/Quote.cs) as Program.cs in a new .NET 10 project.
2. Each trial opens the original loan in a new engine. Compare assigning the number 275000 to B4 with assigning the calculation `=250000+25000` using exactly the same workbook setter. Neither trial calls Enter. Compare assigning the same formula to B4 through Range.Formula and to the intended B1 through the workbook.
3. Run `dnacalc get py-formula.xlsx B1 B4 B5 --json`, `dnacalc diff py-formula.xlsx` and `dnacalc print py-formula.xlsx --out quote.pdf`. For Node or C# replace the prefix with js or cs.

| Assignment | Payment | Annual cost | Formula matches |
|---|---:|---:|---:|
| Number to locked B4, refused | 2,289.67 | 27,476.01 | 2 of 2 |
| [Formula to locked B4](cases/quote48/py-formula.xlsx), accepted | **275,000.00** | **3,300,000.00** | 2 of 2 |
| Range.Formula to locked B4, refused | 2,289.67 | 27,476.01 | 2 of 2 |
| [Formula to unlocked B1](cases/quote48/py-input.xlsx), accepted | 2,518.63 | 30,223.61 | 3 of 3 |

**Observed** — Protection and the B4 lock remain on. Even the formula count stays the same when PMT disappears. The same workbook assignment that caught the number accepts the formula with no warning.

**Expected** — The guide explains that a string starting with an equals sign becomes a formula. Readers also need to know that this changes which edits the setter accepts. Both assignments to B4 should be refused. The Range.Formula control caught the error in all three languages.

**Reproduction** — 2/2 fresh installations or projects per language. Checked all 24 reopened workbooks, 24 PDF contents and 54 matches. In the first C# trial the Range control threw COMException outside the guide's DnaCalcException handler. Repeated the trial with both exceptions handled.
