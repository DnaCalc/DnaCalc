# Recalculating the C sample loses the payment and both checks still pass

**High — a documentation gap when handing a loan to another program.** Linux x64. Guides at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. In a fresh folder unpack the Linux CLI and put its directory on PATH as in `docs/guide/LINUX.md` §1. Download the Linux C archive and run the opening commands in `docs/guide/libraries/c.md` in order.

   ```sh
   tar xzf dnacalc-libraries-*-linux-x64.tar.gz
   cd dnacalc-libraries-*-linux-x64/
   export PKG_CONFIG_PATH=$PWD/lib/pkgconfig LD_LIBRARY_PATH=$PWD/lib
   cc examples/loan.c $(pkg-config --cflags --libs dnacalc) -o loan && ./loan
   ```

2. Check the payment printed at score 640. Run `dnacalc text loan.xlsx` to see the two saved numbers. Follow §2 of the Linux guide with this file. Run `dnacalc recalc loan.xlsx --out new.xlsx`, then `dnacalc diff new.xlsx` and `dnacalc text new.xlsx`.
3. As a check, run `dnacalc diff loan.xlsx` on the original. Run `dnacalc get loan.xlsx B4 B5` to see the saved and recalculated results together.
4. For a numeric example, install the wheel as in `python.md`. Beside loan.xlsx run [checkrate.py](cases/loan-handoff/checkrate.py) with Python 3. It reads the original in two new engines, one with the guide's RATE_FOR registered again. In the latter it adds IFERROR around RATE_FOR with a fallback rate of 9.25%. Run `dnacalc recalc fallback.xlsx --out revised.xlsx`, then `dnacalc diff revised.xlsx` and `dnacalc text revised.xlsx`.

| File | Payment B4 | Interest B5 |
|---|---:|---:|
| [C sample](cases/loan-handoff/loan.xlsx) | 2,666.07 | 389,857.78 |
| [CLI copy](cases/loan-handoff/new.xlsx) | #NAME? | #NAME? |
| [Same score with fallback](cases/loan-handoff/fallback.xlsx) | 2,666.07 | 389,857.78 |
| [CLI copy with fallback](cases/loan-handoff/revised.xlsx) | **2,289.67** | **299,520.10** |

**Observed** — Both recalculations exit 0 with two calculated and zero refused. Both outputs match 2/2 in diff. The fallback silently reduces the monthly quote by 376.41 at the same score. Comparing the original before saving catches two mismatches. Python gets #NAME? without registration and the original amounts with registration.

**Expected** — The shared guide says the engine holds custom functions. Explain at the first C example that the workbook stores the formula and its last answer, while RATE_FOR exists only in the program that registered it. The CLI's README says a calculation it cannot perform will report a refusal. Here a missing function becomes an ordinary worksheet error that IFERROR can hide. This is a gap in the handoff instructions. A reader who needs the original pricing rule should register it in the receiving engine before calculating. Compare against the original before relying on a new copy. Comparing the copy only confirms that the CLI repeats its own result.

**Reproduction** — 2/2 fresh folders with separate archive extractions, builds of the sample, wheel installations and processes. Both complete transcripts matched.
