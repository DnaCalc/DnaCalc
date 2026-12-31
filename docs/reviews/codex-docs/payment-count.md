# The explanation calls the approval test “not needed” as payments rise from 325 to 655

**Confusion with a risk of paying every order.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e` and linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. The shared guide at `b0bf095da98eb7e12151ec911259a33ff1259d26` recommends the explain samples under `crates/calc-hosting-ffi/examples`. The C# equivalent is under `dotnet/examples/Explain` in the same crate.

1. In an empty directory install the released wheel as in `docs/guide/libraries/python.md`. Copy explain.py from the examples folder in the clone and run `python3 explain.py`. The tax example shows 46,345.00. Now run [count.py](cases/pay61/count.py) with Python 3. It uses the sample’s rule for labelling steps and its F9 check on the row count in `=IFERROR(SUM(TAKE(B2:B4,IF(D1,D2,),1)),0)`.
2. The three payments are 75, 250 and 330. D1 is approval and D2 is the limit of two payments. Compare the explanation for FALSE with the one for TRUE. Repeat with an explicit zero after the last comma of IF.
3. Run [pay.py](cases/pay61/pay.py) for the workbook version or start with [orders.xlsx](cases/pay61/orders.xlsx). With the released CLI on PATH run `dnacalc set orders.xlsx D1 TRUE --out on.xlsx --json`, then `dnacalc set on.xlsx D1 FALSE --out off.xlsx --json`.
4. Run `dnacalc get off.xlsx D3 D4 D5 D6 D7`, `dnacalc diff off.xlsx` and `dnacalc print off.xlsx --out off.pdf`. Compare with on.xlsx.

| Approval | IF on its own D3 | TAKE using D3, total D4 | Same IF inside TAKE, total D5 | Explicit zero D6 | IF outside SUM D7 |
|---|---:|---:|---:|---:|---:|
| [TRUE](cases/pay61/approved.xlsx) | 2 | 325 | 325 | 325 | 325 |
| [FALSE](cases/pay61/off.xlsx) | 0 | 0 | **655** | 0 | 0 |

**Observed** — With FALSE, the samples’ printing rule gives `IF(D1,D2,) = not needed`. Asking for that part on its own gives zero. In the calculation, the IF actually supplies a missing argument. TAKE keeps every row. Replaying TAKE with the step value gives all three payments. Replaying with the separate part value gives #CALC! and the fallback pays zero. The Python, JavaScript and C# traces also label D2 “not needed”. Only D2 was skipped.

**Expected** — Someone explaining the extra 330 needs to see that the approval test ran and supplied an omitted row count. The guides should distinguish that case from an unused branch. The C headers describe both uses of DNA_MISSING. The samples give them a single label. For a rule that pays nothing without approval, putting IF around the total as in D7 worked. I have not established how Excel calculates D5.

**Other languages**

- Install the local npm archive as in `javascript.md`. Run [count.mjs](cases/pay61/count.mjs) and [pay.mjs](cases/pay61/pay.mjs) with Node beside the three files from pay.py. The step value is undefined.
- In a fresh .NET 10 console project use the local packages as in `csharp.md`. Put [Count.cs](cases/pay61/Count.cs) in Program.cs and run `dotnet run`. The step value is DnaCalcMissing.
- In the unpacked C package set both environment variables as in `c.md`. Run `cc count.c $(pkg-config --cflags --libs dnacalc_formulas) -o count && ./count` with [count.c](cases/pay61/count.c). It reads the IF step at its exact position. The value is DNA_MISSING.

**Reproduction** — 2/2 fresh folders and processes per language. All four original tax samples worked. All four payment examples labelled the active IF “not needed”. Checked 16 workbook outputs from Python, Node and the CLI against their PDFs. All 80 formulas matched in diff.
