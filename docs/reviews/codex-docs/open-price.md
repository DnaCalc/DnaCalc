# A fully recalculated order still charges the previous price from an open workbook

**High — a customer can be billed 450 for goods worth 750.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `f892b84e054faeac5a4a4eb4696c398e02beb184`.

1. In an empty directory install the released wheel as in `docs/guide/libraries/python.md`. Run `python3 bill.py` with [bill.py](cases/cost52/bill.py). The script makes fresh books for each row below. It writes its own Prices.xlsx.
2. Start with Prices.xlsx open, B1 holding 150. Make a new order in the same engine. Put `='[Prices.xlsx]Sheet1'!$B$1` in B1, 3 in B2 and `=B1*B2` in B3. Read B3 and confirm 450.
3. Change Prices.xlsx B1 to 250, calculate it in full and save it. Keep both books open. Read the order and the last step of B3, then save. Compare with a full order calculation before the read, with and without reading the label A1 first.
4. Run `dnacalc get py-full.xlsx B1 B3`, `dnacalc diff py-full.xlsx` and `dnacalc print py-full.xlsx --out bill.pdf`. Compare with py-label.xlsx. The other languages use js and cs in the filenames.

| Action on the order after changing the price | B1 | B3, last step and printed Due |
|---|---:|---:|
| Read directly | 150 | 450 |
| Full calculation | 150 | 450 |
| Read A1 through Range.Text, then full calculation | 250 | 750 |
| Read B3 through Range.Value2, then full calculation | 250 | 750 |
| Re-enter the identical link, then full calculation | 250 | 750 |

**Observed** — The price book says 250 throughout the comparison. In the first two rows the order saves 150 in both the linked cell and the external link's copy of Prices.xlsx B1. Both formula checks pass on every file. The target is always Prices.xlsx. There are just two books, one direct link, no intervening workbook and no move, rename or undo.

**Expected** — Three units at 250 cost 750. The shared libraries guide says a read calculates what it needs. Section 10zl of `docs/architecture/OBJECT_MODEL.md` describes links following an open source. A heading read should make no difference. The guides should warn scripts that even a full workbook calculation can use an old linked price. In these tests reading the total through the order's Range.Value2 before export gave the current amount.

**Reproduction** — 2/2 fresh folders and processes in each of Python, Node and C#. For Node install the local .tgz as in javascript.md and run `node bill.mjs` with [bill.mjs](cases/cost52/bill.mjs). For C# put [Bill.cs](cases/cost52/Bill.cs) in Program.cs in a fresh .NET 10 console project with DnaCalc.Excel 0.3.1 and run `dotnet run`. Checked all 30 saved link values, worksheet totals and PDFs.
