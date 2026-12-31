# The terminal lists Replace in its catalogue but cannot change just the matching orders

**Dead end for a bulk correction.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `09ef964092a49686e6350d52587d5b7d400c2697`. This is a gap in the terminal instructions. I did not test the graphical grid.

1. Put the released CLI on PATH in a fresh directory with [orders.xlsx](cases/correct55/orders.xlsx). Run `dnacalc skin catalogue --json`. Find `classic.replace`. It lists Ctrl+H and describes replacing every match in one edit. The same command appears in `docs/guide/skinning/catalogue.json`.
2. Run `dnacalc tui orders.xlsx --locale en-US` at 126 columns by 26 rows. Press Right, Down and Shift+Down twice to select B2:B4. The quantities are 3, 1 and 3. Both orders for three need changing to five. Blue needs to stay at one.
3. Press Ctrl+H. Dismiss the message with Escape. Press `/`, type `Replace` and press Escape. Repeat with `Replace All`. Quit with Ctrl+Q.
4. In a terminal that sends Ctrl+Enter, open a fresh copy and select the same range. Type 5 and press Ctrl+Enter. Press Escape twice. Save with Ctrl+S and quit with Ctrl+Q. Compare with `dnacalc set orders.xlsx B2 5 B4 5 --out changed.xlsx --json`. Run `dnacalc get changed.xlsx B2 B3 B4 E5` and `dnacalc print changed.xlsx --out changed.pdf`.

**Observed** — Ctrl+H says “Replace is not in the terminal yet.” Both searches give “No command has these words.” Ctrl+Enter tries to change all three quantities. Blue has only three in stock, so its Stop rule correctly prevents the whole change. The bill stays at 525. The [two explicit edits](cases/correct55/changed.xlsx) give 5, 1 and 5 and print 825.

**Expected** — The Omarchy README offers Excel's keys and a list of all commands. Section 1 of the terminal design linked from MAKE_A_VIEW says only some commands work, but section 2 says the palette opens every command by name. The terminal instructions should distinguish Find from Replace and explain that the shared catalogue includes commands unavailable here. For these orders, check the matching addresses and change just those with set.

**Reproduction** — 2/2 fresh folders with [orders.py](cases/correct55/orders.py), Python 3, pexpect and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Ten independent terminal sessions. Checked twelve PDFs and 96 formula matches. Filling all three with 3 worked. Asking set to change all three to 5 failed without writing a file.
