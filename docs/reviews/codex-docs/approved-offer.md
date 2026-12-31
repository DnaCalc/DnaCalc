# Deleting the previous loan offer removes the newly approved rate

**Data loss.** The only saved offer left charges 2,666.07 a month. The approved payment of 2,289.67 is gone. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `531b8e983f5e5cd1b51f8c2d9ec3e008ffdf7bb3`.

1. Install the local wheel in an empty folder following `docs/guide/libraries/python.md`. Run [offers.py](cases/offer71/offers.py) with Python 3. It takes the guide’s 250,000 loan over 240 months and saves B1:B3 as two scenarios in [offers.xlsx](cases/offer71/offers.xlsx). Draft holds 9.25% and Approved holds 11.5%.
2. Open that workbook in a new engine. Keep both scenario objects from the active sheet. In the script `old` is Approved and `draft` is Draft. Check their names and values.
3. Rename the old offer with `old.Name = "Previous"`. Promote the draft with `draft.Name = "Approved"`. Delete the previous offer with `old.call("Delete")`. Save to a new file. Reopen in a fresh engine, check the remaining scenario and call Show on it.
4. Repeat, selecting the old offer by its position, 2. Then repeat by name, getting `old = sheet.get("Scenarios", "Previous")` again just before Delete.
5. Compare `dnacalc text held-py.xlsx` with `dnacalc text refresh-py.xlsx`. Inspect the scenario name and B3 value in `xl/worksheets/sheet1.xml` inside each file. Run `dnacalc get held-py-shown.xlsx B3 B4` and `dnacalc print held-py-shown.xlsx --out held.pdf`. Repeat for refresh-py-shown.xlsx.

| Object used for Delete | Only scenario left after reopening | Rate | Printed payment after Show |
|---|---|---:|---:|
| [Original, selected by name](cases/offer71/held-py.xlsx) | Previous | 11.50% | 2,666.07 |
| Original, selected by position | Previous | 11.50% | 2,666.07 |
| [Get Previous again](cases/offer71/refresh-py.xlsx) | Approved | 9.25% | 2,289.67 |

**Observed** — Delete succeeds. In a separate run, reading the old object immediately after its rename gives “Object required (424)”. As soon as the draft takes the name Approved, that same old object reports the draft’s 9.25%. Deleting it removes the new offer. Before Show, both worksheet listings are identical and both pass diff. The saved scenarios differ.

**Expected** — The guide introduces Excel’s object model by getting an object and changing its Name. The catalogue describes deleting the chosen scenario. A reference to the previous offer should keep identifying it, or fail clearly if it is no longer valid. Reusing its former name should never redirect a deletion. Tell readers to fetch the intended scenario again and check its values after a rename. The graphical What-if view was not tested. [Excel behaviour is unverified](excel-questions.md).

**Other languages** — Start in a fresh directory beside offers.xlsx for each.

1. Follow javascript.md to install the local npm archive and run [offers.mjs](cases/offer71/offers.mjs) with Node.
2. Add DnaCalc.Excel from both local packages to a fresh .NET 10 console project as in csharp.md. Use [Offers.cs](cases/offer71/Offers.cs) as Program.cs and run `dotnet run`.
3. Follow c.md through unpacking and exporting the two library paths. Put offers.xlsx and [offers.c](cases/offer71/offers.c) in the unpacked directory. Run `cc offers.c $(pkg-config --cflags --libs dnacalc) -o offers && ./offers`. The old and draft object numbers are distinct.

**Reproduction** — 2/2 fresh folders and processes per language, including both ways of selecting the original and the control. All four languages saved byte-identical files per route before Show. Checked the scenario records, formula results and printed payments across 42 files from Python, Node and C#.
