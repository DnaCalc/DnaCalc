# The built-in price example gives #NAME? on both recommended Linux downloads

**Dead end — the model has no price even at run zero.** Linux CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, Python libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guide at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Install the CLI as in `docs/guide/LINUX.md`. Start in a new directory with [standard.xlsx](cases/standard.xlsx) copied to book.xlsx.
2. Take the first two steps from [Uncertain inputs, in Excel](https://dnacalc.com/help/add-ins/#uncertain-inputs-in-excel), also in `docs/user/add-ins.md`. The page says DNA Calc has the function built in. Use the Linux guide’s file commands to enter run 0 in B1, the example price in A1 and a cost for ten units in C1.

   ```sh
   dnacalc set book.xlsx B1 0 A1 '=DNACALC.UNCERTAIN("Price", 36, 40, 44, $B$1)' C1 '=A1*10' --out price.xlsx --json
   dnacalc get price.xlsx A1 B1 C1 --json
   dnacalc diff price.xlsx --json
   ```

3. Use the original fixed price for comparison. Run `dnacalc set price.xlsx A1 40 --out fixed.xlsx --json` and `dnacalc get fixed.xlsx A1 B1 C1 --json`.

**Observed** — A1 and C1 have the error `Name` in both their saved and calculated values. All commands exit 0. Diff confirms the saved errors match the calculation. The fixed price gives 40 and 400. Entering the same formulas in a new Python workbook also returns `#NAME?` for both, with no reason from `book.why("A1")`.

**Expected** — The page promises the most likely value at run 0, so A1 should be 40 and C1 should be 400. The feature was added at `b61a65dda` after both releases. Readers need a version note before replacing prices in a workbook, including that neither of these downloads contains the function. This concerns the releases linked from the guides. I did not test the Windows Excel add-in or the current graphical What-if view.

**Reproduction** — 2/2 clean folders with fresh processes for each command and new Python engines. The fixed-price control passed twice.
