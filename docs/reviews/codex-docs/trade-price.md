# C# XLOOKUP quotes the previous product’s trade price of 75 instead of 400

**High for price lists.** Linux x64, .NET 10, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. The README inside DnaCalc.0.3.1.nupkg and `docs/guide/libraries/csharp.md` at `56909d80981e241045f79a959738f1271cc5b022` both describe a one-dimensional array as one column.

1. In an empty folder create a .NET 10 console project. Add DnaCalc.Excel following the guide with both local 0.3.1 NuGet packages. Use [Catalogue.cs](cases/menu39/Catalogue.cs) as Program.cs. Run `dotnet run`.
2. The script extends the guide’s XLOOKUP to two price columns. Supply codes 101 and 102 in a `double[]`. The price matrix is a `double[,]` with regular and trade prices in that order. Product 101 costs 150 or 75. Product 102 costs 400 or 200.
3. Check ROWS and COLUMNS of the codes. For each product, compare the lookup result with the same call using an explicit two-row, one-column array of codes. Take the first returned price at index [0,0] for each regular order. Write the original flat array to A2:A3 and compare with a worksheet lookup on that range.
4. Run `dnacalc text prices.xlsx`, `dnacalc diff prices.xlsx` and `dnacalc print prices.xlsx --out prices.pdf` on [the saved file](cases/menu39/prices.xlsx) with linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

| Codes passed to XLOOKUP | Result for 101 | Result for 102 | Regular order total |
|---|---|---|---:|
| Flat C# array | 150 and 400 down a column | **75** and 200 down a column | **225** |
| Explicit column | 150 and 75 across a row | **400** and 200 across a row | **550** |
| Sheet A2:A3, first price only | 150 | 400 | **550** |

**Observed** — ROWS gives 1 and COLUMNS gives 2 for the flat array. The lookup therefore selects a price column by product position. The square matrix fits either orientation, so both calls succeed. The first quote looks right. The second takes product 101’s trade price. The printed order totals 225 and all five formulas pass diff.

**Expected** — Under the stated column rule the codes should select rows, giving 150 and 400. The guide should distinguish direct C# worksheet functions, which take a flat array as a row, from writing that array into an addressed column. Use a two-dimensional array with one column for the codes and check the returned dimensions. This uses the named XLOOKUP method with a double array, without Call, a custom function or the object model.

**Reproduction** — 2/2 fresh C# projects with separate package installs. Both saves, prints and full recalculations agreed. With the Python and JavaScript packages installed as in their guides, run [prices.py](cases/menu39/prices.py) with Python 3 and [prices.mjs](cases/menu39/prices.mjs) with Node. Both treated the flat codes as a column and returned the two correct price rows in 2/2 fresh installations each.

## The same lookup after spilling codes from a custom function

1. Repeat step 1 in a fresh folder with [Lists.cs](cases/menu39/Lists.cs). The program returns the codes through registered functions, first as a flat double array, then as an explicit column, then as a flat object array.
2. For product 102 compare the first regular price from the function directly in XLOOKUP (column E) and from its spilled cells (column G). Run `dnacalc text vectors.xlsx` on [the saved file](cases/menu39/vectors.xlsx). The program also recalculates it with the functions registered.

Both flat arrays spill across a row and give **75** either way. The explicit column, worksheet range and SEQUENCE controls all give **400**. Calling the application’s WorksheetFunction.XLookup separately gives 75 with either flat array and 400 with the explicit column, Range or its Value2. When returning a list from a custom C# function, specify both dimensions too.

Reproduced in 2/2 fresh projects that ran the example. One invocation of the .NET tool stopped with an internal CLR error before creating the build output. Repeating the unchanged command completed successfully.

**Reopening the same C# file in another language** — In fresh installations beside vectors.xlsx, run [reopen.py](cases/menu39/reopen.py) with Python 3 or [reopen.mjs](cases/menu39/reopen.mjs) with Node. Each registers the three functions before opening the workbook. Returning the two codes in a flat list changes all four 75s in E5, G5, E11 and G11 to **400** on full calculation. Returning an explicit row restores all four **75s**. The other six prices stay at 400. The shape of the return value matters even when the lookup formulas are unchanged. Verified the saved results in 2/2 fresh installations per language.
