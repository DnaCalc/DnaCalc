# The terminal includes South’s revised charge of 1,000 but the library skips it

**Confusion when checking which branches need new invoices.** All amounts are correct. The difference is in the list of affected cells on the same sheet. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `531b8e983f5e5cd1b51f8c2d9ec3e008ffdf7bb3`.

1. In a fresh directory put the released CLI on PATH. Copy [linked.xlsx](cases/branch71/linked.xlsx) to orders.xlsx. Run `dnacalc tui orders.xlsx --locale en-US` in a terminal 126 columns wide and 26 rows tall. Press Ctrl+Page Down to go from Orders to Rates.
2. North buys two units and South buys four. Press Ctrl+G, type B2 and press Enter. Type 250 and press Enter. The previous unit price was 150. North rises from 300 to 500, South from 600 to 1,000 and the total from 900 to 1,500.
3. Go to B2 again. Press `/`, type Select All Dependents and press Enter. Press Ctrl+B to mark the selection, then Ctrl+S. Wait for Saved and quit with Ctrl+Q. Run `dnacalc print orders.xlsx --out orders.pdf` and check page two. On a fresh copy repeat from D4 after the price edit using Select All Precedents.
4. Repeat with [local.xlsx](cases/branch71/local.xlsx). The only formula change is Rates!D2. It now multiplies B2 by D3 directly. In the linked version the same multiplication happens on Orders and Rates!D2 reads Orders!C2. [mark.py](cases/branch71/mark.py) runs both reviews and the Direct versions with Python 3 and pexpect beside the original files.
5. In a new folder install the wheel following `docs/guide/libraries/python.md`. Run [orders.py](cases/branch71/orders.py) with Python 3. It creates both originals, reopens each, activates Rates, recalculates fully before and after the edit and prints the corresponding Range properties and the calculation steps.
6. For Node install the local npm archive following javascript.md and run [orders.mjs](cases/branch71/orders.mjs) beside the originals. For C# use [Orders.cs](cases/branch71/Orders.cs) as Program.cs in a new .NET 10 console project with DnaCalc.Excel from the two local packages. Copy the originals there and run `dotnet run`.

| Review on Rates | Terminal, linked | Three libraries, linked | All four, local |
|---|---|---|---|
| All dependents of B2 | [C2, D2, D4](cases/branch71/linked-AllDependents.xlsx) | C2, D4 | C2, D2, D4 |
| All precedents of D4 | B2, C2, D2, C3, D3 | B2, C2, D2, C3 | B2, C2, D2, C3, D3 |

**Observed** — The libraries find the new total but miss South’s changed charge in D2. Going backwards they miss South’s quantity in D3. The terminal reaches both through Orders without selecting any cells on Orders. All four agree on direct references in both layouts.

**Expected** — The catalogue describes following formulas at every level. Someone translating this review to the guides’ Excel object model needs to know that a path leaving the active sheet can stop there, even when it returns to that sheet. Check each sheet separately or compare the charges before and after the edit. The Python steps show the complete path when read one formula at a time. This could be an intended limit of the Excel object model. [Excel behaviour is unverified](excel-questions.md). There is no spill or multi-cell starting selection.

**Reproduction** — 2/2 fresh folders and processes per language and 16 terminal sessions in total. The three libraries saved byte-identical revised files for each layout. All 64 printed pages and 192 formula comparisons agreed on the amounts.
