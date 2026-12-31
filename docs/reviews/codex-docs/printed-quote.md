# Printing a saved quote brings back an expired discount and cuts 450 to 300

**High for sending prices to customers.** Documentation gap in `docs/guide/LINUX.md` §2, the library guides and the file commands linked from `docs/user/agents.md` at `727c33869171a7d238b0bc2cc313a6e38e618a57`. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder put the released CLI on PATH and install the local wheel as in the Python guide. In this shell run `export TZ=Africa/Johannesburg`. Run [quote.py](cases/print-quote/quote.py) with Python 3. Generate new files each time and print within the next hour.
2. Run `dnacalc text book.xlsx`. The order is for six units. The offer ended an hour before the order, so the saved unit price is 75, the amount due is 450 and the status is Regular. B4 uses NOW(). In fixed.xlsx B4 takes the order timestamp from B8.
3. Run the guide's `dnacalc print book.xlsx --out book.pdf`, then `dnacalc print book.xlsx --out book.png --dpi 96`. Compare Priced at, Ordered at and Due. Run `dnacalc get book.xlsx B3 B4 B5 B6 B7 B8 --json` to compare saved and recalculated values. Repeat with fixed.xlsx and separate output names.
4. For Node install the released npm archive. Run [quote.mjs](cases/print-quote/quote.mjs) beside both workbooks to calculate them fully and save fresh copies. Repeat the text, print and get commands with node-book.xlsx and node-fixed.xlsx.

| At 04:06 SAST, offer ended at 03:06 | Priced at | Due | Status |
|---|---|---:|---|
| Both libraries, as saved | 04:06 | 450 | Regular |
| [Print with NOW()](cases/print-quote/book-quote.png) | 02:06 | **300** | Discount |
| [Print at the order time](cases/print-quote/fixed-quote.png) | 04:06 | 450 | Regular |

**Observed** — The printed quote prices the order two hours before it was placed. Both PDF and PNG commands exit 0. The CLI read shows 450 cached and 300 calculated for B6. The file still contains 450 after printing.

**Expected** — A quote printed seconds later should still charge 450. The CLI help says print recalculates and NOW uses UTC. Python and Node use the local clock by default. These conventions may be intentional. The guides should warn that printing can change a price when the deadline is in local time. To preserve the order price, use the recorded transaction time in the comparison. No macro, manual calculation or clock override inside the engine is involved.

**Reproduction** — 2/2 fresh installations and newly timed pairs in each language. Checked the amounts in all eight PDFs and eight PNGs. File checksums before and after printing matched.
