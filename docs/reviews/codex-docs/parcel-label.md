# Two parcel numbers get the same label and the second parcel is billed at 85 instead of 375

**High for billing by parcel label.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. “A function of your own” in the Python, C# and JavaScript guides and the shared README under `docs/guide/libraries` at `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`.

1. In a fresh folder install the published Python wheel as in `python.md`. Run [parcel.py](cases/parcels43/parcel.py) with Python 3. It saves parcel numbers 1234567890123456 and 1234567890123457 with charges of 85 and 375. LABEL_FOR takes a `str` and puts “Box-” before it.
2. Compare B2 and B3, then the two charges for the second parcel. B5 uses XLOOKUP by label and C5 uses the original number. The script also tries the [same digits stored as text](cases/parcels43/text.xlsx) and [15-digit numbers](cases/parcels43/short.xlsx).
3. In a new .NET 10 console project add DnaCalc.Excel following `csharp.md`, using both 0.3.1 NuGet packages locally. Copy the three Python workbooks there, put [Parcel.cs](cases/parcels43/Parcel.cs) in Program.cs and run `dotnet run`. The parameter type is `string`.
4. Beside the originals install the released npm package as in `javascript.md` and run [parcel.mjs](cases/parcels43/parcel.mjs) with Node. It adds the same prefix using String. All scripts reopen and calculate in full with the function registered.
5. With linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, run `dnacalc text number.xlsx` and repeat for cs-number.xlsx and node-number.xlsx. This reads the saved results without needing the function in the CLI.

| Saved file | Labels for the two 16-digit numbers | By label | By number |
|---|---|---:|---:|
| [Python](cases/parcels43/number.xlsx) | Both Box-1.23456789012346e+15 | **85** | 375 |
| [C#](cases/parcels43/cs-number.xlsx) | Both Box-1.23456789012346E+15 | **85** | 375 |
| [Node](cases/parcels43/node-number.xlsx) | Box-1234567890123456 and Box-1234567890123457 | 375 | 375 |

**Observed** — Both original numbers remain distinct in the worksheet XML and in the CLI listing. The text parameters lose the last digit before the function adds its prefix. Python’s `dnacalc/formulas.py` uses 15 significant digits. XLOOKUP takes the first matching label. Both controls gave 375 by either key in all three languages.

**Expected** — The shared guide promises the same answers for the same workbook. A reader converting these numbers to labels needs to know that the language’s parameter conversion can merge two keys. Store identifiers as text from the outset. This happens even with exactly representable integers, unlike [losing a digit during import](lookup-id.md).

**Reproduction** — 2/2 fresh installations or projects per language. Verified all 18 saved sheets. Corresponding files were byte-identical across runs. In both Python installations [batch.py](cases/parcels43/batch.py) tested 100 consecutive numbers at each length from 13 to 16 digits. At 16 digits just 11 distinct labels remained with `str`. Receiving these whole numbers as Python integers and converting them inside the function kept all 100. At each shorter length both methods kept all 100.

**Scope of the text check** — This keeps the labels distinct for XLOOKUP. For SUMIF and COUNTIF, see [the Excel question](excel-questions.md) on long text codes. Prefixing the text codes with “Box-” kept those two checks separate as well.
