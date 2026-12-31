# Making space above two payments erases which depot gets each amount

**Data loss.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `07b9703acaef2f5a61e5b13712400e78ba8aad81`.

1. In a fresh folder put the released CLI on PATH and copy in [pay.xlsx](cases/pay83/pay.xlsx) and [swap.xlsx](cases/pay83/swap.xlsx). Run `dnacalc print pay.xlsx --out pay.pdf`. Each line crosses out the depot that must **not** be paid. South gets 115 and North gets 230. The second file reverses those instructions.
2. Copy pay.xlsx to down.xlsx. Run `dnacalc tui down.xlsx --locale en-US` in a 126×26 terminal. Press Ctrl+G, type `A2:C2` and press Enter. Press `/`, type `Insert Cells` and press Enter. Confirm **Shift cells down** with Enter.
3. Press Ctrl+S, wait for Saved and quit with Ctrl+Q. Run `dnacalc diff down.xlsx` and `dnacalc print down.xlsx --out down.png --dpi 144`.
4. Repeat on a new copy called row.xlsx, choosing **Entire row** with Down and Enter. Repeat both edits on swap.xlsx with new output names. Compare the four PNGs. For the PDF check, run `dnacalc print down.xlsx --out down.pdf` and repeat on the other shifted list.

| [Entire row](cases/pay83/term-pay-row.xlsx) | [Shift cells down](cases/pay83/term-pay-down.xlsx) |
|---|---|
| ![Only South remains for 115 and only North for 230](cases/pay83/term-pay-row-crop.png) | ![Both depots remain on both payments](cases/pay83/term-pay-down-crop.png) |

**Observed** — The two opposite lists produce byte-identical PNGs after Shift cells down. Both PDFs also lose the marks. The four formulas pass diff and the total remains 345. The two whole-row prints keep the original choices. Undo restores the marks, Redo removes them again. Deleting the newly inserted cells to shift the payments back up leaves both choices unmarked.

**Check the saved file** — Run `python3 inspect_pay.py pay.xlsx down.xlsx row.xlsx` with [inspect_pay.py](cases/pay83/inspect_pay.py). In down.xlsx both A3 and A4 use the same plain text entry. The two original entries still exist in xl/sharedStrings.xml but neither cell uses them. Looking for strike tags alone misses the loss.

**Expected** — Moving a payment should keep the instruction with it. Section 11 of `docs/user/classic-grid.md` presents both insertion choices. The guide and the object model examples should warn that shifting cells can discard formatting on part of a label. Use an entire row where the layout permits it, or put just the intended recipient in each cell. Check the printed names as well as the amounts. This concerns the released Linux terminal and libraries. The graphical grid was not tested.

## Library checks

1. Start each language in a fresh folder with pay.xlsx. Install the local wheel or npm archive following `docs/guide/libraries/python.md` or `javascript.md`. Run [pay.py](cases/pay83/pay.py) with Python 3 or [pay.mjs](cases/pay83/pay.mjs) with Node.
2. For C# add DnaCalc.Excel in a new .NET 10 console project with both packages available locally as in csharp.md. Use [Pay.cs](cases/pay83/Pay.cs) as Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands. Put pay.xlsx and [pay.c](cases/pay83/pay.c) there and run `cc pay.c $(pkg-config --cflags --libs dnacalc) -o pay && ./pay`.
3. Inspect and print the outputs as above. Each program compares Insert with shift down on A2:C2 and Insert on its EntireRow. All four languages save identical workbooks for each method.

**Reproduction** — 2/2 independent directories with new installations, inputs and processes per language. [make.py](cases/pay83/make.py) makes the two test lists with the wheel. [terminal.py](cases/pay83/terminal.py) repeats the terminal edits with Python 3 and pexpect. The 24 sessions include four right shifts, each of which lost only the mark on the moved payment. All four Undo checks restored both marks. Checked 44 PDFs, 44 PNGs and 176 formula matches across the two runs.

In 2/2 further runs of [moves.py](cases/pay83/moves.py) after make.py, deleting the headings and shifting up also stripped both labels. Inserting below them left both intact. A line through an entire cell survived the shift.
