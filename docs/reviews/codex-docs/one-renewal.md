# A formula change addressed to three renewals updates only the first

**High — a bill for 450 goes out for 350.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. Start in an empty folder with a release package installed as in `docs/guide/libraries/python.md`, `javascript.md` or `csharp.md`. Run [renew.py](cases/renew/renew.py) with `python3 renew.py`, [renew.mjs](cases/renew/renew.mjs) with `node renew.mjs`, or [Renew.cs](cases/renew/Renew.cs) as Program.cs with `dotnet run` in a new .NET 10 console project with DnaCalc.Excel.
2. Set D1:D2 to the old and new prices, 100 and 150. Start three renewals in B1, B2 and B3 with `=$D$1` in each. Total them in B4 with `=SUM(B1:B3)`.
3. Change all three to use D2 with one assignment, for example `book["B1:B3"] = "=$D$2"` in Python. Save, reopen and recalculate fully. Check **each** formula with `dnacalc text py-range.xlsx`, then run `dnacalc diff py-range.xlsx`. Use the js or cs prefix for the other languages.
4. Compare with two fresh controls, assigning the single number 150 to that range and assigning the new formula one cell at a time.

| Update | Response | B1, B2, B3 after reopening | Total |
|---|---|---|---:|
| One number for the range | Refused, three values required | 100, 100, 100 | 300 |
| [One formula for the range](cases/renew/py-range.xlsx) | Accepted | 150, 100, 100 | **350** |
| [Formula for each cell](cases/renew/py-each.xlsx) | Accepted | 150, 150, 150 | 450 |

**Observed** — The range assignment silently leaves B2 and B3 pointing at the old price. All four saved results pass diff because the formulas still present calculate correctly.

**Expected** — The guides use the same setter for ranges and formulas. I would expect either a refusal before any change, as for one number, or all three cells updated. The reference is absolute so no choice of relative offsets is involved. Readers need to know that a single formula string takes a different route from a number and reaches only the first cell. Assign it separately to each address. The shared guide says strings inside a list stay text.

**Reproduction** — 2/2 fresh folders and processes in each language, including two independent .NET projects. The six range outputs were byte-for-byte identical. The worksheet XML confirmed the totals in all 18 files.
