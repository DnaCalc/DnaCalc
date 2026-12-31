# Adding the calculation under a receipt total stops both PDF and PNG printing

**Dead end for printing with the guide’s C++ function.** The CLI asks for calculation after confirming that every result is current. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides and objects.cpp at `9dfabff335557760d2d969c2a675be985edb9504`.

1. In a clean checkout run the cargo xtask, cc and clang++ commands under “Excel's objects in C++” in section 2 of `docs/architecture/LINUX_ADDINS.md`. Put the resulting objects.xll beside [receipt.xlsx](cases/print90/receipt.xlsx) in a fresh directory. Put the released CLI on PATH.
2. Use sections 2 and 4 of `docs/guide/LINUX.md`. Print the sample’s three prices, then show how they were added. Use Bash and only the trusted local add-in.

   ```sh
   opts=(--addin "$PWD/objects.xll" --macro-level unguarded --json)
   dnacalc print receipt.xlsx --out receipt.pdf "${opts[@]}"
   dnacalc set receipt.xlsx B6 '=FORMULA_OF("B5")' --out sample.xlsx "${opts[@]}"
   dnacalc print sample.xlsx --out sample.pdf "${opts[@]}"
   ```

3. Follow the message by recalculating. Inspect [the saved result](cases/print90/again.xlsx) and try both output formats.

   ```sh
   dnacalc recalc sample.xlsx --out again.xlsx "${opts[@]}"
   dnacalc get again.xlsx B5 B6 "${opts[@]}"
   dnacalc diff again.xlsx "${opts[@]}"
   dnacalc print again.xlsx --out again.pdf "${opts[@]}"
   dnacalc print again.xlsx --out again.png "${opts[@]}"
   ```

4. Repeat step 2 using `=FORMULATEXT(B5)` in B6 and [sheet.xlsx](cases/print90/sheet.xlsx) as the output. Print this copy with the same add-in loaded.

**Observed** — The original prints. After adding FORMULA_OF both print formats exit 2 with “Calculate or resolve stale, refused or uncalculated formulas before printing.” Recalc reports two calculated, zero refused and zero not current. Get shows 7.75 and the text `=SUM(B2:B4)` in both stored and calculated fields. Both formulas pass diff. Neither format prints even then. Without the add-in the PDF gives #NAME? for the calculation. The worksheet function prints the same 7.75 and the complete formula.

**Expected** — The CLI help explicitly lists print among the commands accepting native add-ins. The function reads one short formula on the same sheet. The reader needs either a printable receipt or a message identifying which cell still prevents printing and why recalculation did not help. For showing this formula in the report, FORMULATEXT worked. No Office manifest, VBA or asynchronous call is involved.

**Reproduction** — 2/2 fresh folders with independent add-in builds. To regenerate the receipt use [receipt.py](cases/print90/receipt.py) with the libraries-v0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Run [print.sh](cases/print90/print.sh) with Bash. Across the two runs all eight attempts using the C++ function failed and all eight control prints worked. Additional PDF attempts with `--wait 0`, `--wait 1` and `--wait 5` gave the same refusal.
