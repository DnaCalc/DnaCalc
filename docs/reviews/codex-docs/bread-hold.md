# Recording Tea’s payment after a sort removes Bread’s inspection hold

**Data loss in a dispatch list.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `83a144b5fc495421b2d542a5e0509e84bb842805`. This is a documentation gap. I haven’t checked whether Excel also keeps the note object at the old address.

1. In an empty directory install the local wheel as in `docs/guide/libraries/python.md`. With Python 3 run [dispatch.py](cases/tea84/dispatch.py) to make [dispatch.xlsx](cases/tea84/dispatch.xlsx). Tea in A3 needs payment. Bread in A4 needs inspection. The sheet prints its notes at the end with cell addresses.
2. Run [release.py](cases/tea84/release.py). Open the file and get A3’s Comment. Read its text and parent address. Sort A2:C4 by units from largest to smallest. Read the same object's address and text again and use its Text method to record “PAID - send”. Calculate fully and save.
3. With the released CLI on PATH run `dnacalc print py-kept.xlsx --out kept.pdf` and `dnacalc diff py-kept.xlsx`. Match the printed row numbers on page one with the two notes on page two.
4. Repeat with py-sort.xlsx, py-again.xlsx and py-before.xlsx, using separate PDF names. The first only sorts. The second gets Tea’s note again after sorting. The third updates it before the sort.

| Saved instructions | Tea in A2, bill 2,250 | Bread in A3, bill 1,500 |
|---|---|---|
| [Sort alone](cases/tea84/py-sort.xlsx) | HOLD for payment | HOLD for inspection |
| [Keep the note object](cases/tea84/py-kept.xlsx) | HOLD for payment | **PAID - send** |
| [Find Tea again](cases/tea84/py-again.xlsx) or write first | PAID - send | HOLD for inspection |

![The sorted page puts Tea in A2 and Bread in A3](cases/tea84/py-kept-1-crop.png)

| Kept object, page two | Found Tea again, page two |
|---|---|
| ![A3 says PAID - send](cases/tea84/py-kept-2-crop.png) | ![A3 says HOLD for inspection](cases/tea84/py-again-2-crop.png) |

**Observed** — The original note object still gives $A$3. Its text has changed from the payment hold to the inspection hold. The write succeeds and the inspection requirement disappears from the saved notes. All four formulas pass diff and the total stays at 4,500. Sorting alone moves both notes to the correct orders.

**Expected** — Someone recording a payment for Tea needs Bread to stay on hold. The object model sections of the library guides should explain that a Comment obtained before sorting can refer to a different order afterwards. Find the order again by its identifier and get its current Comment before editing, or finish the note before sorting.

**Other languages** — In separate fresh folders with dispatch.xlsx, follow javascript.md for the local package and run [release.mjs](cases/tea84/release.mjs) with Node. For C# add DnaCalc.Excel to a .NET 10 console project with both packages available locally as in csharp.md. Use [Release.cs](cases/tea84/Release.cs) as Program.cs and run `dotnet run`. It [specifies orientation 1](sort-bill.md) to sort from top to bottom. For C follow c.md through the directory and export steps. Put the workbook and [release.c](cases/tea84/release.c) there and run `cc release.c $(pkg-config --cflags --libs dnacalc) -o release && ./release`.

**Reproduction** — 2/2 fresh installations and processes per language. The four libraries saved identical files for each method. Checked 32 two-page PDFs and 128 formula matches. In two runs of [orders.py](cases/tea84/orders.py) next to dispatch.xlsx, each trying six arrangements of the quantities in both directions, the retained object updated Tea four times, overwrote Bread’s hold four times and raised error 1004 four times when Milk occupied A3 without a note. Getting Tea’s note again succeeded in all 12 trials each time.

## Keeping the payment link also credits Bread

1. In a new folder with the wheel and dispatch.xlsx, run [post.py](cases/tea84/post.py) with Python 3. In [register.xlsx](cases/tea84/register.xlsx), the three order names link to B8, B9 and B10 in a separate receipt register below the list. Only the order list is sorted.
2. Keep the internal Hyperlink on A3. Confirm Tea and Sheet1!B9. After the same sort, follow that object and record 750 at the selected cell. Compare with getting Tea’s link again in A2 or posting before sorting.
3. Run `dnacalc print deposit-kept.xlsx --out deposit.pdf` and `dnacalc diff deposit-kept.xlsx`. Compare B9:C11 with deposit-again.xlsx.

The [retained link](cases/tea84/deposit-kept.xlsx) now reports B10 and credits Bread. Tea still owes 2,250. [Finding Tea again](cases/tea84/deposit-again.xlsx) credits B9 and leaves 1,500 due on each order. Both copies have the correct stored links and show 3,750 outstanding. Checking the destinations after saving misses the wrong deposit. Reproduced in 2/2 fresh installations with six PDFs and 48 formula matches.
