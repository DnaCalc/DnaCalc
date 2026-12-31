# Sorting North’s charges puts its milk order on South’s invoice and cuts both bills to 600

**High for billing.** A sort started inside a filtered list moves an order beyond the filter. This is a missing warning for terminal users. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In a fresh directory put the published CLI on PATH. Copy [invoice.xlsx](cases/invoices85/invoice.xlsx) to one.xlsx. Run `dnacalc tui one.xlsx --locale en-US` at 126 columns by 26 rows. A5:C9 is filtered to North. The three charges total 4,500. With a deposit of 150, Pay now is 4,350. The subtotal sits directly below the filter in A10.
2. Press Ctrl+G, type `A6` and press Enter. Press `/`, type `Sort Descending` and press Enter. Answer Yes to the headings question with Enter. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get one.xlsx B3 A6 A10 E2 F2`, `dnacalc diff one.xlsx` and `dnacalc print one.xlsx --out north.pdf`. E2 and F2 independently sum the orders for each branch and subtract the same deposit.
4. Copy one.xlsx to one-south.xlsx. Open it in the terminal. Go to C5 with Ctrl+G and choose **Clear Filter** from the same command palette. Go to C7, the South order for Juice. Choose **Filter by Selected Cell's Value**. Save and quit as before. Repeat the three checks using one-south.xlsx and south.pdf.
5. Start again from invoice.xlsx. In step 2 go to `A5:C9` instead of A6. Repeat from [gap.xlsx](cases/invoices85/gap.xlsx) using A6. It leaves one empty row above the subtotal.

| Start of sort | North due | South due | Orders printed for South |
|---|---:|---:|---|
| [A6](cases/invoices85/one.xlsx) | **600** | **600** | Juice and North’s Milk |
| A5:C9 | 4,350 | 2,450 | Juice |
| A6 with a blank row before Total | 4,350 | 2,450 | Juice |
| A6 then Undo before saving | 4,350 | 2,450 | Juice |

| [South after starting at A6](cases/invoices85/one-south.xlsx) | [South after selecting the list](cases/invoices85/range-south.xlsx) |
|---|---|
| ![North’s 750 appears on South’s invoice and Pay now reads 600](cases/invoices85/one-south-crop.png) | ![The only order is South’s 2600 and Pay now reads 2450](cases/invoices85/range-south-crop.png) |

**Observed** — The headings prompt shows Count 17, including both subtotal cells. The sort moves the subtotal to A6 and changes it to `SUBTOTAL(109,A2:A5)`, worth zero. Milk moves to A10. Pay now still subtracts the deposit from A10, now 750. The saved filter stays at A5:C9. Switching to South hides the subtotal but cannot hide Milk. Reapply on North also hides the subtotal and leaves 600 due. All four formulas pass diff. Their saved results agree with the new layout.

**Expected** — The command catalogue in `docs/guide/skinning/catalogue.json` says Sort Descending from one cell uses the surrounding region. Readers need to know that this region can run past the end of an active filter, even through a SUBTOTAL. Sorting by charge should leave each order available to its own branch. Specify the entire filtered rectangle including headings, or leave a blank row before the subtotal. The terminal instructions should explain that the headings question does not exclude totals. [Excel’s choice of range is unchecked](excel-questions.md).

**Reproduction** — 2/2 fresh folders. Run [invoice.py](cases/invoices85/invoice.py) with Python 3 and the libraries-v0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`, then [arrange.py](cases/invoices85/arrange.py) with pexpect. Verified the stored filter, hidden rows, 28 independent terminal sessions, 32 PDFs and 128 formula matches including the inputs. Redo restored the two bills for 600. Each file was byte-identical across the two runs.
