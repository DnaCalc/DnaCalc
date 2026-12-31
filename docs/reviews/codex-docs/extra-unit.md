# Entering six units with five left passes Stop once and fails on the same cell the second time

**High for stock control.** The shop sells 11 of its 10 units and prints 825. The Stop rule already covers the entry cell before anyone types. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `416aede2009f95859df2640ae78ddcfd5d7de0b6`. This is a gap in the entry instructions. [Excel behaviour is unverified](excel-questions.md).

1. In a fresh folder put the released CLI on PATH. Copy [grow-custom.xlsx](cases/limit59/grow-custom.xlsx) to orders.xlsx. Units are 75 each. The Orders table ends at row 4. Stock is 10, Sold is 5 and Left is 5. The custom Stop rule on **A2:A12** requires Left to stay at or above zero.
2. Run `dnacalc tui orders.xlsx --locale en-US` in a 126×26 terminal. From A1 press Down four times to A5, type `6` and press Enter. The table extends to row 5. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get orders.xlsx A5 E8 E9 E10`, `dnacalc diff orders.xlsx` and `dnacalc print orders.xlsx --out orders.pdf`. On a fresh copy repeat step 2 but before saving press Up, type the same `6` and press Enter. Press Escape after the Stop message. Also try correcting the entry to 5.
4. For the script route run `dnacalc set grow-custom.xlsx A5 6 --out new.xlsx` on the untouched input. Repeat with the other inputs below, choosing a new output name each time. Each pair uses the same stock calculation with two kinds of Stop rule.

| Table and Sold formula before entry | Custom | Whole number | Result for six units |
|---|---|---|---|
| Through row 4, SUM of table units | [grow-custom](cases/limit59/grow-custom.xlsx) | [grow-whole](cases/limit59/grow-whole.xlsx) | **Accepted, −1 left, invoice 825** |
| Through blank row 5, same SUM | [ready-custom](cases/limit59/ready-custom.xlsx) | [ready-whole](cases/limit59/ready-whole.xlsx) | Refused, 5 left, invoice 375 |
| Through row 4, SUM of A2:A12 | [range-custom](cases/limit59/range-custom.xlsx) | [range-whole](cases/limit59/range-whole.xlsx) | Refused, 5 left, invoice 375 |

**Observed** — The first entry on the growing table saves [six at 75](cases/limit59/grid-grow-custom-6.xlsx) without an alert. Typing the same six again now gives “Stock: Too many units” and leaves the first six in place. The custom rule is `=$E$9>=0`. The whole number maximum at A5 is `=$E$9+A5`, adding back this row's quantity to the remaining stock. Both rules return False on A5 after saving and reopening. All seven formulas pass diff. Five units work in all six inputs and give an invoice of 750.

**Expected** — Section 18 of `docs/user/classic-grid.md` describes Stop as rejecting an invalid entry. The Linux guide describes set as typing into cells, and the shared library guide describes entry the same way. Warn readers that a limit based on the table total can let the very edit that extends the table exceed it. In a template, include blank rows in the table first or use a total that already includes the entry cells. In a script check the remaining balance before issuing the invoice. This example uses automatic calculation, an ordinary digit and an existing rule throughout.

**Reproduction** — 2/2 fresh folders for the terminal, CLI, Python, Node, C# and C. The CLI reported zero refusals on both growing tables and exited 2 without an output on the four controls. C gave statuses 0 and 2 respectively. Across 136 files including inputs, controls, corrections and recalculations, 32 saved a negative balance. All 924 formula checks passed and all 136 PDFs agreed with the saved values.

## Run the other entry routes

1. In a fresh folder with the local wheel installed as in python.md, run [orders.py](cases/limit59/orders.py) with Python 3. It creates all six inputs and checks the rule on A5 before and after entry. [type_orders.py](cases/limit59/type_orders.py) uses pexpect to repeat the terminal trials.
2. Install the local npm archive as in javascript.md and run [orders.mjs](cases/limit59/orders.mjs) with Node. In a fresh .NET 10 console project with DnaCalc.Excel from the two local packages, use [Orders.cs](cases/limit59/Orders.cs) as Program.cs. Put the six inputs beside it and run `dotnet run`.
3. Follow c.md through the export command in the unpacked Linux package. Copy in the six inputs and [orders.c](cases/limit59/orders.c). Run `cc orders.c $(pkg-config --cflags --libs dnacalc) -o orders && ./orders`.
