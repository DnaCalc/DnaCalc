# The CLI confirms a VBA invoice for 1,500 but cannot print it

**Dead end.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides and fixtures at `073564bf387cde6b0e2d772daeb3bdb480598a6e`. The refusal to run VBA during print appears deliberate. The help and the recovery message leave the reader stuck.

1. Put the released CLI on PATH. In a new folder put [book.xlsx](cases/gross49/book.xlsx) and the two repository test files `probe.xlam` and `local.xlsm` from `crates/calc-doc/tests/fixtures/vba_udf_names/`. Run `dnacalc --help` and check the commands listed for `--addin`.
2. Following sections 2 and 4 of `docs/guide/LINUX.md`, use the VBA add-in in Guarded mode.

   ```sh
   dnacalc set book.xlsx B2 '=AddFunc(2)' --addin probe.xlam --macro-level guarded --out price.xlsx
   dnacalc get price.xlsx B2 B4 --addin probe.xlam --macro-level guarded --json
   dnacalc diff price.xlsx --addin probe.xlam --macro-level guarded
   dnacalc print price.xlsx --addin probe.xlam --macro-level guarded --out price.pdf --json
   ```

3. Try printing the same price.xlsx without `--addin probe.xlam`. Also try the original book.xlsx with the add-in even though no cell needs it.
4. To check an invoice with the function inside the workbook, install the local 0.3.1 wheel as in `docs/guide/libraries/python.md` and run [service.py](cases/service49/service.py) with Python 3. It replaces the fixture’s test rows with a six-unit order and verifies that the VBA project is unchanged. MyFunc adds 100 to the base of 150.

   ```sh
   dnacalc set clean.xlsm B2 '=MyFunc(B1)' --out price.xlsm --macro-level guarded
   dnacalc get price.xlsm B2 B4 --macro-level guarded --json
   dnacalc diff price.xlsm --macro-level guarded
   dnacalc print price.xlsm --out service.pdf --macro-level guarded --json
   dnacalc recalc price.xlsm --out copy.xlsm --macro-level guarded
   dnacalc print copy.xlsm --out copy.pdf --macro-level guarded --json
   ```

5. Repeat step 4 from clean.xlsm with `=B1+100` in B2 and separate output names.

| Source of charge | Calculated charge | Total | Print result |
|---|---:|---:|---|
| VBA add-in | 3,002 | 18,012 | Exit 2, “print runs no VBA, so it does not load probe.xlam” |
| Workbook VBA | 250 | 1,500 | Exit 2, asks for calculation both times |
| Worksheet addition in the same XLSM | 250 | 1,500 | Both PDFs show 1,500 |

**Observed** — Both formulas match in every diff. Even an unused VBA add-in stops print. Dropping the add-in option produces a PDF with #NAME? in both calculated fields. With the function in the workbook, print says “Calculate or resolve stale, refused or uncalculated formulas before printing.” Recalculating and getting both current values gives no way forward. Wrapping MyFunc in IFERROR gives the same refusal.

**Expected** — The CLI help lists print under `--addin` and gives the macro level required for VBA add-ins. Readers need the exception there and in the Linux guide. Print opens the workbook without VBA in `open_with_native` in `apps/dnacalc/src/session.rs`. The message should identify that limitation when a workbook relies on a VBA function. For this order, a separate copy using the equivalent ordinary formula worked. Simply omitting the add-in can send the customer an unusable invoice.

**Reproduction** — 2/2 fresh folders, independent commands, with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e` for the workbook preparation. Verified the contents of all six PDFs produced and the refusals for the VBA orders. The source files were left intact.
