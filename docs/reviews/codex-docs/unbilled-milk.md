# Confirming a price formula leaves the next four units of milk off the invoice

**High for billing.** The printed list includes the new order without charging for it. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `07b9703acaef2f5a61e5b13712400e78ba8aad81`.

1. In an empty folder put the Linux CLI on PATH and copy [orders.xlsx](cases/milk81/orders.xlsx) to book.xlsx. The Orders table has three lines worth 1,135. Each Bill uses FILTER to find the one price for the item. Milk costs 150.
2. Follow the terminal introduction in `docs/user/README.md`. Run `dnacalc tui book.xlsx --locale en-US` at 126 columns and 26 rows. Press Ctrl+G, type C3 and press Enter. Press F2. The editor shows `=[@Qty]*@FILTER($F$2:$F$4,$E$2:$E$4=[@Item])`. Press Enter without typing. The bill for five units is still 750.
3. Press Ctrl+G, type A5 and press Enter. Type Milk, Tab, 4, Enter. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc get book.xlsx A5 B5 C5 F7 F8 --json`, `dnacalc diff book.xlsx` and `dnacalc print book.xlsx --out bill.pdf`.
5. Repeat on fresh copies with Escape instead of Enter at step 2, then with Enter followed by one Ctrl+Z. Repeat with [lookup.xlsx](cases/milk81/lookup.xlsx), which uses XLOOKUP against the same three prices.

| At C3 before adding the order | Table after saving | C5 | Lines | Printed invoice |
|---|---|---:|---:|---:|
| [F2 then Enter](cases/milk81/orders-confirm.xlsx) | A1:C4 | Empty | 3 | **1,135** |
| [F2 then Escape](cases/milk81/orders-escape.xlsx) | A1:C5 | 600 | 4 | 1,735 |
| F2 then Enter and Undo | A1:C5 | 600 | 4 | 1,735 |
| XLOOKUP, all three routes | A1:C5 | 600 | 4 | 1,735 |

**Observed** — After confirmation the blue border stops before the new order. All five formulas pass diff. The file stores all three original bills as single-cell array formulas. With Escape they stay ordinary formulas and all six formulas pass. Both prints show the same four orders.

![After Enter the last four units have no bill](cases/milk81/orders-confirm.png)

![After Escape the last line adds 600](cases/milk81/orders-escape.png)

**Expected** — Confirming the displayed formula without changing it should leave the next order billable. Four more units at 150 bring the total to 1,735. Warn readers of the terminal and library guides that re-entering a calculated column’s formula can stop the table growing. Use Escape for inspection and check the line count and last charge after adding an order. The two inputs here were explicitly entered on both routes. The [product list case](catalogue-row.md) depends on setting a literal first.

## From a script

1. With orders.xlsx in a fresh directory use sections 2 and 6 of `docs/guide/LINUX.md`. Run `dnacalc get orders.xlsx C3 --json`. Put an equals sign before the returned formula and enter it again with `dnacalc set orders.xlsx C3 '=Orders[[#This Row],[Qty]]*_xlfn._xlws.FILTER($F$2:$F$4,$E$2:$E$4=Orders[[#This Row],[Item]])' --out checked.xlsx --json`.
2. Run `dnacalc set checked.xlsx A5 Milk B5 4 --out next.xlsx --json`. It reports zero refusals and zero results out of date. Check next.xlsx as in step 4 above. Starting the second command with orders.xlsx gives 1,735 instead of 1,135.
3. Install the wheel and npm archive following python.md and javascript.md under `docs/guide/libraries`. [orders.py](cases/milk81/orders.py) makes both inputs. Run [append.py](cases/milk81/append.py) with Python 3 and [append.mjs](cases/milk81/append.mjs) with Node. [terminal.py](cases/milk81/terminal.py) repeats the key sequences if pexpect is available.
4. In a fresh .NET 10 console project add DnaCalc.Excel from both local packages as in csharp.md. Use [Append.cs](cases/milk81/Append.cs) as Program.cs beside both inputs and run `dotnet run`. For C follow c.md through the two exports. In the unpacked directory beside both inputs run `cc append.c $(pkg-config --cflags --libs dnacalc) -o append && ./append` with [append.c](cases/milk81/append.c).

**Reproduction** — 2/2 fresh folders and processes per route. All four languages lost the 600 after reading and re-entering C3 through the workbook. In Python and Node, assigning Range.Formula to itself kept the 600. Explicit ListRows.Add after re-entry stopped with a message about calculated-column metadata. Checked 12 terminal sessions, 72 saved table ranges and PDFs and 412 formula matches. Excel’s handling of the edit is [unverified](excel-questions.md).

## The next three orders also go unbilled

1. Start with the saved orders-confirm.xlsx above. Run `dnacalc set orders-confirm.xlsx A6 Bread B6 2 A7 Tea B7 3 A8 Milk B8 4 --out confirm-long.xlsx --json`. Run `dnacalc print confirm-long.xlsx --out confirm-long.pdf`.
2. Repeat with orders-escape.xlsx and separate output names. Compare the printed bills and the line counts.

In 2/2 fresh runs both prints showed all seven quantities. After Enter the invoice still counted three lines for 1,135. After Escape it counted seven for 2,700. The difference is now **1,565**. Entering each quantity before its product gave the same saved totals. All five formulas passed diff in the short bill and all nine in the complete bill.
