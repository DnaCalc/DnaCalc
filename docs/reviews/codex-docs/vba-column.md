# Following the shared array rule in VBA counts three deliveries as one

**Wrong data — a fee of 25 per order totals 25 instead of 75.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. In a fresh directory place [fees.xlsm](cases/fees.xlsm) and `libdnacalc.so` from the Linux x64 C release as in `docs/guide/libraries/vba.md`. Put the Linux CLI on PATH. This test workbook contains the package's DnaCalc module and [Fees.bas](cases/Fees.bas). Inspect it with `dnacalc text fees.xlsm` before allowing its library calls.
2. Run the following commands. The guide requires Unguarded for Declare. Use only the inspected workbook and the verified library.

   ```sh
   dnacalc run fees.xlsm --macro Fees.Track --macro-level unguarded --json
   dnacalc run fees.xlsm --macro Fees.DeliveryFees --macro-level unguarded --json
   dnacalc run fees.xlsm --macro Fees.ColumnFees --macro-level unguarded --json
   ```

3. Compare the result values. DeliveryFees uses `25 * DnaCall("ROWS", Array(100, 200, 300))`. ColumnFees uses the same three order numbers in a two-dimensional array with three rows and one column.
4. With the release wheel installed, compare `python3 -c 'import dnacalc as d; print(25 * d.Engine().ROWS([100, 200, 300]))'`.

**Observed** — Track reports `1 x 3 vs 3 x 1`. The fees are **25** for the flat VBA array, 75 for the explicit column and 75 in Python. Every call succeeds.

**Expected** — “What to know in every language” in the shared README says “A flat list is one column”. A reader counting rows on that basis expects three. The released DnaCalc.bas actually documents a flat array as a row in a comment above its private Fill routine. The shared and VBA guides should explain this exception and how to supply a column. No change to VBA's own array convention is assumed.

**Reproduction** — 2/2 freshly generated workbooks, each in a separate directory. Both the default JIT and explicit `--vba-backend vm3` gave the same results in fresh processes. The Python control passed twice.
