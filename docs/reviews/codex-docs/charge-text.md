# A formula assigned to a Text cell leaves 225 off the invoice

**High — the saved total is short and the comparison passes.** Documentation gap in `docs/guide/libraries/README.md` at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`. Linux x64, Python 3.14.4 and Node 25.8.1, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder install the published wheel and npm archive as in the language guides. Copy [bill8.py](cases/charge/bill8.py) and [bill8.mjs](cases/charge/bill8.mjs) there.
2. Run `python3 bill8.py`. It makes two invoices with 100 already charged, three units at 75 on the next line and SUM in C4. Empty C3 has the [Text format](cases/charge/Text.xlsx) in one and [General](cases/charge/General.xlsx) in the other.
3. The script opens each file and assigns `book["C3"] = "=A3*B3"` as a single string. It saves, reopens, calculates in full and reads C3:C4. Run `node bill8.mjs` to do the same with `book.set` on the originals.
4. Check the [Python](cases/charge/python-Text.xlsx) and [Node](cases/charge/node-Text.xlsx) outputs with `dnacalc text python-Text.xlsx` and `dnacalc diff node-Text.xlsx`. Compare the corresponding files ending in General.xlsx.

**Observed** — Both scripts succeed. With Text, C3 contains the literal characters `=A3*B3`, C4 is **100**, and diff matches the only formula. With General, C3 is 225, C4 is **325**, and diff matches two formulas. Changing the format after reopening leaves the total at 100 until the formula is assigned again.

**Expected** — The shared guide says a text beginning with `=` becomes a formula when assigned outside a list. Following that rule gives an expected invoice of 325. The guide needs to mention the existing Text format as another exception. Checking the destination format before writing, or changing it to General and then assigning again, gets the intended result. SUM correctly skips the text it receives.

**Reproduction** — 2/2 fresh folders and processes per language. Both controls gave 325 each time.

**C# cross-check** — In a fresh .NET 10 console project with the 0.3.1 DnaCalc.Excel package, use [InvoiceCodes.cs](cases/InvoiceCodes.cs) as Program.cs. Copy Text.xlsx and General.xlsx from step 2 into the project and run `dotnet run`. The invoice section gave 100 versus 325 after reopening in 2/2 separate projects. Changing the format and assigning again gave 325 each time.

## The agent guide’s Budget example can show the right charge while omitting the whole new amount from the total

Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. The commands are from “Workbook files” in `docs/user/agents.md` at `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`.

1. In a fresh folder put the released CLI on PATH and copy [amount.xlsx](cases/budget41/amount.xlsx) to Budget.xlsx. One earlier item costs 100 before tax and 115 with tax. The empty B2 is formatted as Text. Row 4 totals each column with SUM.
2. Run the three instructions as printed.

```sh
dnacalc text Budget.xlsx
dnacalc set Budget.xlsx B2 1200 C2 '=B2*1.15' --out New.xlsx --json
dnacalc get New.xlsx C2 --json
```

3. Check both columns with `dnacalc get New.xlsx B2 C2 B4 C4 --json`. Run `dnacalc diff New.xlsx` and `dnacalc print New.xlsx --out budget.pdf`. Compare with fresh copies of [normal.xlsx](cases/budget41/normal.xlsx), [charge.xlsx](cases/budget41/charge.xlsx) and [both.xlsx](cases/budget41/both.xlsx).

| Empty cells formatted as Text | C2 from the guide’s last command | Printed Amount total | Printed With tax total |
|---|---|---:|---:|
| [Neither](cases/budget41/normal-new.xlsx) | 1380 | 1,300 | 1,495 |
| [B2](cases/budget41/amount-new.xlsx) | 1380 | **100** | 1,495 |
| [C2](cases/budget41/charge-new.xlsx) | Literal =B2*1.15 | 1,300 | **115** |
| Both | Literal =B2*1.15 | **100** | **115** |

**Observed** — The starting listings are identical. The four edits all exit 0 with zero refusals. When B2 is Text, the JSON from set identifies 1200 as text. Multiplication still gives 1,380, but SUM ignores the 1,200. The first two trials even have identical C2 reads. All remaining formulas pass diff.

**Expected** — The guide should state the format assumption behind the example and point to the value types in the set result. For this budget both target cells need to accept numeric and formula entry. Checking only the new charge can miss a wrong subtotal.

**Reproduction** — 2/2 independent folders. [budget.py](cases/budget41/budget.py) generates the four templates using the 0.3.1 Python wheel. All eight prints and full recalculations agreed with the saved files.
