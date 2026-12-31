# The view guide asks for the sheet, then refuses the named rate even with its sheet

**Dead end for view authors.** Linux CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, skinning guide at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Install the Linux command-line tarball. Start in a new directory with [rates.xlsx](cases/rates.xlsx). Run `dnacalc text rates.xlsx`. North and South each define TaxRate for their own A1. South also defines LocalRate. NorthRate is a workbook-wide name.
2. Confirm that both local rates work. Run `dnacalc get rates.xlsx 'South!B1' 'South!C1' --json`. The formulas `=North!TaxRate` and `=South!TaxRate` give 15 and 60.
3. Follow “Bind cells” in `docs/guide/skinning/index.html`. Run `dnacalc skin bind rates.xlsx TaxRate --out first.xlsx`. Follow the error's advice with `dnacalc skin bind rates.xlsx 'South!TaxRate' --out second.xlsx`.
4. Repeat with `North!TaxRate`, `LocalRate` and `South!LocalRate` separately. For comparison try `NorthRate` and `South!A1`, with a new output path each time.

**Observed** — The first command reports AmbiguousName and asks for the sheet. With the sheet, both rates give RequiresResolution and the same instruction to supply the sheet. Even LocalRate, which occurs only once, is “unavailable” alone and gives RequiresResolution with South. Each refusal exits 2 without a file. The workbook-wide name and the cell each give an anchor and save successfully.

**Expected** — Refusing the ambiguous spelling makes sense. Once qualified, the name identifies one source. The guide says defined names work and explains that binding a cell and binding a name for it give distinct anchors. Tell readers which names the command currently accepts and that a workbook-wide name works here. Binding the cell directly loses the distinction the guide describes.

**Reproduction** — 2/2 fresh directories with independently generated two-sheet workbooks and new CLI processes. Both controls passed each time. Inserting a row in the guide's separate Loan.xlsx example also moved all six existing anchors correctly.
