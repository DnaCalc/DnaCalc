# A VBA reader cannot get the delivery fee when the price beside it is unavailable

**Dead end for a row import.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8329dced3bab40bb999957d547e3484aab89471e`.

1. In a fresh folder put [fees.xlsm](cases/vba34/fees.xlsm) beside the verified C package’s lib/libdnacalc.so, as in `docs/guide/libraries/vba.md`. Put the CLI on PATH. Inspect `dnacalc text fees.xlsm` before allowing Declare calls. The workbook contains the package’s DnaCalc module and [this example](cases/vba34/fees.bas).
2. Run `dnacalc run fees.xlsm --macro Examples.CheckThis --arg 0 --macro-level unguarded --vba-backend jit --json`. The example makes a workbook in memory. A1 uses the Python guide’s unavailable price example `=STOCKHISTORY("MSFT",46000)`. B1 holds the delivery fee 10. Read A1:B1 with DnaGet and return the second value.
3. Repeat with arguments 1, 2 and 3. The first two replace the price with `=1/0` and 150 respectively. The third keeps STOCKHISTORY and reads B1 alone. Repeat all four with `--vba-backend vm3`.

**Observed** — Argument 0 stops the macro with runtime error 5 from DnaCalc and exit status 1. The message says a formula uses something DNA Calc cannot do yet. It gives neither a cell address nor the reason. The other three calls return 10 and exit 0. The failure happens on the read, before the macro can check either item.

**Expected** — “What to know in every language” in the shared README describes an Unsupported value and a way to ask why. The released DnaCalc.bas instead raises error 5 in One, before returning an array, and exposes no corresponding why call. The VBA guide should explain that this stops an entire range read. Catch the read error and check cells separately if other columns are still needed. An ordinary worksheet error does come back as a value.

**Reproduction** — 2/2 independently prepared workbooks in fresh folders under each engine, with a new process per call. All 12 controls returned the fee. Excel and Windows unchecked.
