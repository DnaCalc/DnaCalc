# Naming the current rate makes the tax preview use last year’s figures

**High for scripts exporting quotes.** Documentation gap in the library guide and its linked Explain samples at `09ef964092a49686e6350d52587d5b7d400c2697`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. The examples as printed work. These are sample rates.

1. In an empty directory install the release wheel as in `docs/guide/libraries/python.md`. Copy `crates/calc-hosting-ffi/examples/explain.py` there and run `python3 explain.py`. The example taxes the part of 520,000 above 370,500 at 31%, giving 46,345.
2. Run [tax.py](cases/tax53/tax.py) with Python 3. Rates now has two years side by side. B2:B3 holds the old figures. C2:C3 holds the new limit of 450,000 and rate of 20%. Keep the row numbers fixed and allow the column to vary by year.
3. Compare using `Rates!C$2` and `Rates!C$3` directly in the expression with giving those references to the sample's Limit and Rate names. Both previews start in the default position. Look at the list of problems and the addresses read.
4. Repeat the named calculation with `tax.place("A1")`. Finally keep the default position and use `=Rates!$C$2` and `=Rates!$C$3` in the names, following the sample's use of dollar signs.
5. With linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, run `dnacalc text tax.xlsx`, `dnacalc diff tax.xlsx` and `dnacalc print tax.xlsx --out tax.pdf` on [the export](cases/tax53/tax.xlsx). Compare B2:B6 on the first page with the two years on page two.

| Preview | Rates cells read | Tax |
|---|---|---:|
| Direct references | C2 and C3 | 14,000 |
| Same references through names | **B2 and B3** | **46,345** |
| Same names, placed at A1 | C2 and C3 | 14,000 |
| Fixed column in the names | C2 and C3 | 14,000 |

**Observed** — No problems in any preview. The export prints 46,345 beside three quotes and a worksheet calculation of 14,000. The worksheet formula passes diff. The four exported previews are constants.

**Expected** — Someone naming the two inputs for 2026 needs to know why the sample fixes both coordinates. The intended amount is (520,000 − 450,000) × 20% = 14,000. A column left relative in a name is an offset from column A, applied at the formula's position. The default position is the last cell of Sheet1, so two columns to the right wraps to B. The same reference directly in the formula uses C. This appears intentional. The C header mentions placement for ROW and @. Explain that placement affects names too. For a fixed year's quote keep both dollar signs and verify the addresses in `reads`.

**Other languages** — In fresh directories run [tax.mjs](cases/tax53/tax.mjs) with Node after the guide's npm install. For C# use [Tax.cs](cases/tax53/Tax.cs) as Program.cs in a new .NET 10 console project with the local DnaCalc.Excel 0.3.1 package and run `dotnet run`. For C put [tax.c](cases/tax53/tax.c) in the unpacked release, set the two paths as in `c.md` and run `cc tax.c $(pkg-config --cflags --libs dnacalc_formulas) -o tax && ./tax`.

**Reproduction** — 2/2 fresh directories and processes per language. The four original Explain programs matched their expected files. All four adaptations gave the table above. Both Python exports retained the amounts on full recalculation and in print. In [960 additional Python checks](cases/tax53/regional.py) across six regions, the position and the dollar signs predicted every column and amount, whether placement came before or after defining the names.
