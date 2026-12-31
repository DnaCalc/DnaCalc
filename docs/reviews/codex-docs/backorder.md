# The terminal invoices ten units with six in stock and skips the backorder warning

**High for order entry.** A shop can invoice four units worth 300 without the requested confirmation. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `416aede2009f95859df2640ae78ddcfd5d7de0b6`. This is a gap in the terminal and library instructions. The graphical grid was not checked.

1. In a fresh folder put the released CLI on PATH. Copy [warning.xlsx](cases/back58/warning.xlsx) to order.xlsx. Blue has six units available at 75 each. B2 allows whole quantities up to C2. The workbook asks the clerk to “Confirm backorder before invoicing.” The alert style is Warning, so a clerk can agree to an exception.
2. Run `dnacalc tui order.xlsx --locale en-US` at 126 columns by 26 rows. Press Right and Down to B2, type `10`, press Enter and wait a second. Press Escape to cancel any warning, then Ctrl+S. Wait for the save and press Ctrl+Q.
3. Run `dnacalc get order.xlsx B2 C2 D5`, `dnacalc diff order.xlsx` and `dnacalc print order.xlsx --out order.pdf`. Repeat on fresh copies of [information.xlsx](cases/back58/information.xlsx) and [stop.xlsx](cases/back58/stop.xlsx). Try 6 in place of 10 as a control. [type_order.py](cases/back58/type_order.py) runs all six trials with Python 3 and pexpect beside the three originals.
4. For the live App copy [app-warning.xlsx](cases/back58/app-warning.xlsx) and [app-warning.json](cases/back58/app-warning.json) to the folder. Run `dnacalc skin validate app-warning.json --workbook app-warning.xlsx` and `dnacalc tui app-warning.xlsx --app --locale en-US`. Start on Blue and repeat from typing 10.

| Entry | Alert shown | Saved order | Invoice |
|---|---|---:|---:|
| [10 with Warning](cases/back58/warning-10.xlsx) | None | 10 | **1,425** |
| 10 with Information | None | 10 | **1,425** |
| 10 with Stop | Review stock | 3 | 900 |
| 6 with any of the three | None | 6 | 1,125 |

**Observed** — The terminal returns to Ready and Escape leaves 10 in the cell. The invoice shows 750 for Blue. All four formulas pass diff. The saved rule still has its message and ShowError enabled. On reopening, B2’s Validation.Value is False. The live App gives the same results.

**Expected** — Section 18 of `docs/user/classic-grid.md` describes a pause to keep or cancel an invalid entry. The terminal introduction in `docs/user/README.md` needs to say that Warning and Information can be accepted silently here. The missing choice matters even though the clerk is allowed to accept a backorder. Explain that only Stop interrupted this entry. For scripts, check the rule on the edited cell before issuing the invoice.

**Reproduction** — 2/2 fresh folders per route, 24 completed terminal sessions. Checked the alert and quantity in the saved files, the four formulas and the PDF contents. The Stop control needed a separate check of the saved file in the App because the terminal sometimes redraws only part of the word Saved.

## Scripted entry

1. On the original run `dnacalc set warning.xlsx B2 10 --out cli.xlsx --json`. Try each style with its own output name. The CLI reports zero refusals and gives no warning for either permissive style. Stop exits 2 with the message and leaves no output.
2. In a new folder install the wheel as in `docs/guide/libraries/python.md`. Run [stock.py](cases/back58/stock.py) with Python 3 to make the three originals and try workbook entry. Install the npm archive as in javascript.md and run [order.mjs](cases/back58/order.mjs) with Node. In a fresh .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md. Put [Order.cs](cases/back58/Order.cs) in Program.cs beside the three originals and run `dotnet run`.
3. In the unpacked C package follow c.md through the export command. Copy in the originals and [order.c](cases/back58/order.c). Run `cc order.c $(pkg-config --cflags --libs dnacalc) -o order && ./order`.

The shared library guide describes entry as typing. In 2/2 fresh runs per language, Warning and Information saved 1,425 without an exception or failure status. All three object model checks returned False for validity. C returned status 0 for both entries and 2 for Stop. Across the terminal, CLI and library checks, all 64 PDFs matched the saved figures and all 256 formulas passed diff.
