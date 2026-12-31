# Removing a duplicate North ticket deletes South’s only order too

**Data loss.** The saved list loses 30 units and 2,250 due. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In a fresh directory put the released CLI on PATH and run `dnacalc skin catalogue --json`. Look up `classic.remove-duplicates`. It describes comparing what the chosen columns show. Install the release wheel as in `docs/guide/libraries/python.md`. Run [tickets.py](cases/tickets85/tickets.py) with Python 3.
2. Print [rule.xlsx](cases/tickets85/rule.xlsx) with `dnacalc print rule.xlsx --out rule.png`. Repeat with [direct.xlsx](cases/tickets85/direct.xlsx) using another output name. The PNGs are byte-identical. Both lists have one repeated ticket, North-101 for 750. South-101 for 2,250 occurs once.
3. For each file the script opens a new engine, calculates fully and runs `RemoveDuplicates` on A1:D5 with headings and Ticket as the comparison column. Run `dnacalc get py-rule-ticket.xlsx B2 B3 B4 D7`, `dnacalc diff py-rule-ticket.xlsx` and `dnacalc print py-rule-ticket.xlsx --out ticket.pdf`.
4. Repeat those checks on py-direct-ticket.xlsx and py-rule-depot.xlsx. The last run adds Depot to the comparison. Use separate output names.

![The two original lists both print North-101 twice and South-101 once](cases/tickets85/rule-crop.png)

| [Ticket alone with the rule](cases/tickets85/py-rule-ticket.xlsx) | [Ticket and Depot with the rule](cases/tickets85/py-rule-depot.xlsx) |
|---|---|
| ![South disappears and only 2250 remains](cases/tickets85/py-rule-ticket-crop.png) | ![Three tickets remain with 4500 due](cases/tickets85/py-rule-depot-crop.png) |

**Observed** — The three 101s are numbers. In rule.xlsx the number format adds North- and a conditional format changes the prefix to South- when B says South. A3 shows South-101 in the terminal and print. Its DisplayFormat.NumberFormat also says South. Its Text property says **North-101**. Removing duplicates on Ticket erases both the North repeat and the South sale. All three surviving formulas pass diff. In direct.xlsx the same formats are set on each cell directly. Ticket alone then leaves 4,500 due, as it does with [text labels](cases/tickets85/text.xlsx).

**Expected** — The catalogue in `docs/guide/skinning/catalogue.json` describes removing rows that show the same as an earlier row. The library guides should warn that the object model can ignore number formats supplied by conditional rules when deciding which rows to delete. Include Depot with Ticket, or store the full ticket as text. Both kept South. [Excel behaviour is unchecked](excel-questions.md). I tested the library method. The terminal palette did not offer Remove Duplicates.

**Other languages** — In separate new directories copy rule.xlsx, direct.xlsx and text.xlsx. Install the local npm archive as in javascript.md and run [tickets.mjs](cases/tickets85/tickets.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, put [Tickets.cs](cases/tickets85/Tickets.cs) in Program.cs and run `dotnet run`. For C follow c.md through the directory and environment steps. Put the three files and [tickets.c](cases/tickets85/tickets.c) there and run `cc tickets.c $(pkg-config --cflags --libs dnacalc) -o tickets && ./tickets`.

## Filtering from South also selects both North-101 rows

1. In a fresh folder open the original with `dnacalc tui rule.xlsx --locale en-US` at 126 columns by 26 rows. Press Ctrl+G, type `A3` and press Enter. Check for South-101 in the grid. Press `/`, type `Filter by Selected Cell's Value` and press Enter. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
2. Run `dnacalc get rule.xlsx D7` and `dnacalc print rule.xlsx --out south.pdf`. Check the filter value in xl/worksheets/sheet1.xml. Repeat with direct.xlsx, then use B3 on a fresh copy of each.

The [conditional format](cases/tickets85/filter-rule-A3.xlsx) saves a filter for **North-101** and prints three rows for 3,750. The [direct format](cases/tickets85/filter-direct-A3.xlsx) saves South-101 and prints only South for 2,250. Selecting by B3 gives just South in both.

**Reproduction** — 2/2 fresh installations per language. The four libraries wrote identical files for each of nine comparisons, including comparing all four columns, which kept the three distinct orders. Ran [choose.py](cases/tickets85/choose.py) with Python 3 and pexpect for 12 independent terminal sessions. Checked 90 PDFs and 370 matching formulas including the inputs. Each saved file matched its counterpart from the other run byte for byte.
