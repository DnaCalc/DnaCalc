# The payment form rejects 115.00 on a bill for 115.00

**Dead end for dispatch.** The largest accepted payment in cents leaves the order on WAIT. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `32db7eddedbaaa82d24867f422fecafc1e3dbca7`.

1. In a fresh folder put the released CLI on PATH and copy [Budget.xlsx](cases/balance79/Budget.xlsx) and [Compare.xlsx](cases/balance79/Compare.xlsx) there. Both allow payments up to the tax-inclusive amount in C2. Budget uses a decimal Stop rule on D2 with maximum `=C2`. Compare uses a custom Stop rule `=D2<=C2`.
2. Follow “Workbook files” in `docs/user/agents.md`. The guide's price of 1,200 works. Leave the tax formula in place and try a smaller order.

   ```sh
   dnacalc text Budget.xlsx
   dnacalc set Budget.xlsx B2 1200 C2 '=B2*1.15' --out New.xlsx --json
   dnacalc get New.xlsx C2 --json
   dnacalc set New.xlsx D2 1380 --out full.xlsx --json
   dnacalc set New.xlsx B2 100 --out bill.xlsx --json
   dnacalc get bill.xlsx C2 D4 F4 --json
   dnacalc set bill.xlsx D2 115 --out paid.xlsx --json
   ```

3. Run `dnacalc tui bill.xlsx --locale en-US` in a 126×26 terminal. From A1 press Right three times and Down. Type `115.00` and press Enter. Read the message. Press Escape, Ctrl+S, wait for Saved and quit with Ctrl+Q. Check D2 with get. Repeat on fresh copies with 114.99 and 115.01.
4. Run `dnacalc set Compare.xlsx B2 100 C2 '=B2*1.15' --out custom.xlsx --json`. Repeat the same payments on custom.xlsx. Print the accepted files with `dnacalc print` and `--out`.

**Observed** — In [bill.xlsx](cases/balance79/bill.xlsx) the tendered 115 in B4 passes both worksheet tests, `=B4<=C2` and `=B4=C2`. The last CLI command exits 2 with “Over bill” and writes no file. The terminal shows the same message and keeps Paid at zero. Both accept 114.99. The custom rule accepts 115. Both reject 115.01.

![The decimal rule allows 114.99 and the order waits for one cent](cases/balance79/bill-114.99.png)

![The custom rule allows 115.00 and releases the order](cases/balance79/custom-115.png)

**Expected** — A reader using the guide’s calculation for a payment ceiling needs to be able to enter the displayed bill in full. The raw C2 result is 114.99999999999999. The numeric limit uses a direct comparison in `crates/calc-host/src/validation.rs`. The worksheet comparison treats the amounts as equal. The guide should tell readers to round a monetary ceiling to the units accepted by the form. Here `=ROUND(B2*1.15,2)` worked with the original Stop rule. This may be intentional spreadsheet behaviour. [Excel is unchecked](excel-questions.md).

**Reproduction** — 2/2 fresh folders, CLI processes and terminal runs per case. To repeat the matrix, install the local wheel as in python.md. Run [invoice.py](cases/balance79/invoice.py) with Python 3, then `bash test.sh` using [test.sh](cases/balance79/test.sh). Run [enter.py](cases/balance79/enter.py) with Python 3 and pexpect. Verified 32 terminal sessions, 64 PDFs and 320 matching formula results.

**How often** — In each run [sweep.py](cases/balance79/sweep.py) tried whole net prices from 1 through 1,000. It calculated the tender in integer cents. All 1,000 displayed totals and both worksheet checks agreed with the tender. Entering it failed **499 times** with the original rule. The custom comparison, rounding to cents and calculating `=B2+B2*15%` each accepted all 1,000.
