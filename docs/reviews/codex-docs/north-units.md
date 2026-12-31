# Pasting the same formula makes South bill seven units for an order of two

**High for invoicing.** The copied totals follow future changes to North. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `9dfabff335557760d2d969c2a675be985edb9504`. This is a gap in the instructions for copying between tables. [Excel’s behaviour is unchecked](excel-questions.md).

1. Put the released CLI on PATH in a fresh directory. Copy [tables.xlsx](cases/total88/tables.xlsx) to terminal-tables.xlsx. Run `dnacalc tui terminal-tables.xlsx` at 126 columns by 26 rows. South has two units at 100 and five at 50. Its total is 450.
2. Press Ctrl+Page Down twice to North. Press Right twice, Down and Shift+Down to select C2:C3. Press Ctrl+C. Press Ctrl+Page Up twice to South. Press Right twice and Down to C2. Both C2 cells show `=[@Units]*[@Price]` in the formula bar.
3. Press Ctrl+V, Esc, Ctrl+S and Ctrl+Q. Run `dnacalc get terminal-tables.xlsx 'South!C2' 'South!C3' 'South!C5'` and `dnacalc diff terminal-tables.xlsx`. Print South with `dnacalc print terminal-tables.xlsx --sheet South --out south.pdf`.
4. Change only North’s quantity with `dnacalc set terminal-tables.xlsx 'North!A2' 7 --out edited-terminal-tables.xlsx --json`. Print South again from the new file.
5. Repeat with [plain.xlsx](cases/total88/plain.xlsx), using different output names. These are the same three tables with the multiplication written as `=A2*B2` and `=A3*B3`. The two starting prints of South are identical.

| Before | [Paste](cases/total88/terminal-tables.xlsx) | [After North changes](cases/total88/edited-terminal-tables.xlsx) |
|---|---|---|
| ![South 450](cases/total88/tables-crop.png) | ![South 300](cases/total88/terminal-tables-crop.png) | ![South 900 with two units at 100 billed as 700](cases/total88/edited-terminal-tables-crop.png) |

**Observed** — Paste writes `=NorthOrders[@Units]*NorthOrders[@Price]` in South. Its original two and five remain in place. The bill drops to 300, then rises to 900. All nine formulas pass diff each time. In the control South stays at 450.

**Library route** — Install the wheel as in `docs/guide/libraries/python.md`. Run [orders.py](cases/total88/orders.py) to recreate both inputs, then [totals.py](cases/total88/totals.py). FillAcrossSheets with contents alone gives [three bills of 300](cases/total88/py-tables.xlsx) in place of 450, 600 and 300. Copy to South also links it to North. [Assigning the displayed formula](cases/total88/py-assign.xlsx) to C2:C3 in each destination preserves all three totals.

**Expected** — The guide’s catalogue describes copying the contents to the same place on the other worksheets. Someone applying the same row calculation to each branch needs to know that the table name hidden in the source formula can become explicit on paste. Check which table a pasted formula names before sending bills. For these sheets, ordinary cell references or assigning the formula text kept each bill tied to its own quantities.

**Reproduction** — 2/2 fresh setups in the terminal and each of four libraries. Checked 120 printed pages and 360 formula matches. To repeat FillAcrossSheets, copy both inputs to each fresh folder. Install the local package as in javascript.md and run [totals.mjs](cases/total88/totals.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the local packages as in csharp.md, put [Totals.cs](cases/total88/Totals.cs) in Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands. Put both inputs and [totals.c](cases/total88/totals.c) there and run `cc totals.c $(pkg-config --cflags --libs dnacalc) -o totals && ./totals`.
