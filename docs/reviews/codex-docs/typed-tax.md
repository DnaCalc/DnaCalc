# A custom function calculates 0.18 in tax on an amount the workbook reads as 1,200

**High — a thousandfold error can reach a saved invoice.** Documentation gap in the Python and C# guides at `8404e287515833b4d410d62b2ec9939b819c10b4`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder install the release wheel as in `docs/guide/libraries/python.md`. Run [tax.py](cases/tax/tax.py) with `python3 tax.py`. For C#, start a fresh .NET 10 console project, add the released DnaCalc.Excel package as in `csharp.md`, use [Tax.cs](cases/tax/Tax.cs) as Program.cs and run `dotnet run`.
2. Both scripts combine “Settings” and “A function of your own”. The engine uses `de-DE`. The function SALES_TAX takes a Python `float` or C# `double` and returns 15% of its input. Column A contains two prices imported as text and one number.
3. Compare `=VALUE(A1)` in B1, `=SALES_TAX(A1)` in C1 and `=SALES_TAX(B1)` in D1. Check the two control rows. Python also reopens the saved workbook in the same engine.

| Input | VALUE | Direct tax | Tax after VALUE |
|---|---:|---:|---:|
| Text `1.200` | 1200 | **0.18** | 180 |
| Text `1.200,00` | 1200 | #VALUE! | 180 |
| Number 1200 | 1200 | 180 | 180 |

**Observed** — Both typed functions take the period in the first row as a decimal point, silently accepting 1.2. The first row survives reopening. The [saved file](cases/tax/tax.xlsx) also contains 0.18 and 180 as cached results. Read the cached fields with `dnacalc get tax.xlsx C1 D1 --json`. Recalculation outside the script needs the custom function registered.

**Expected** — A reader applying the selected region to these imported prices expects 180 in each row. The shared guide describes the effect of locale on VALUE and entry. The language guides say the parameter type converts the cell value but leave the conversion rules unstated. They should warn that typed arguments can interpret numeric text differently from VALUE in the same engine. Convert regional text with VALUE first or pass numbers. This concerns function arguments, separate from the CLI's formula punctuation.

**Reproduction** — 2/2 fresh installations per language. The four saved workbooks were byte-for-byte identical.

## A decimal comma also produces an overcharge in C#

Same release, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. In a fresh folder with the released wheel, run [decimal14.py](cases/decimal/decimal14.py) with Python 3. It replaces the thousands examples with decimal prices under de-DE.
2. In a fresh .NET 10 project with DnaCalc.Excel 0.3.1 put [Decimal14.cs](cases/decimal/Decimal14.cs) in Program.cs and the [Python file](cases/decimal/decimal.xlsx) beside it. Run `dotnet run`. The C# program registers the same tax rate and recalculates in full.
3. Run `dnacalc text decimal-cs.xlsx` to compare C and D in the [saved result](cases/decimal/decimal-cs.xlsx).

For text `12,50`, C# saves 187.5 in C1 and 1.875 after VALUE in D1. For `1,20`, the answers are 18 and 0.18. The decimal comma disappears in the direct conversion. Python gives #VALUE! for each direct call. Both languages return 1.875 for numeric 12.5 and agree after VALUE. Reproduced in 2/2 independent pairs of projects. The same guidance about converting regional text first prevents this hundredfold overcharge.
