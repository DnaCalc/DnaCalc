# Terminal Paste Special has no way to skip missing prices or multiply the list

**Dead end for a batch price change.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.

1. In an empty directory put the release CLI on PATH. Run `dnacalc skin catalogue --json` and find `classic.paste-special`. Take a copy of [prices.xlsx](cases/prices27/prices.xlsx) and run `dnacalc tui prices.xlsx` in a 126×34 terminal. B2:B6 holds five prices. The new list in C2:C6 leaves coffee unchanged (blank) and makes cake free (zero).
2. Press Right twice, Down and Shift+Down four times. Copy with Ctrl+C. Press Left to B2 and Ctrl+Alt+V. From Values press Down eight times. Look for Skip Blanks and Multiply. Press Escape.
3. Press `/`, type `Skip Blanks` and read the result. Press Escape. Repeat with `Multiply` and `Paste Add`. Quit without pasting.
4. On fresh copies, repeat step 2 and press Enter on Values instead of moving down. Save with Ctrl+S and quit with Ctrl+Q. Compare with pressing Ctrl+Z before saving. Run `dnacalc get prices.xlsx B3 B4 B7 D7` and `dnacalc print prices.xlsx --out prices.pdf` on each copy.

**Observed** — The choices wrap back to Values after Formulas, Values and number formats, Formulas and number formats, Look (formats only), All except borders, Transpose and All. Each search gives “No command has these words.” Paste Link works separately. Values clears coffee's 5 and writes zero for cake, exactly as an ordinary replacement would. The printed total before tax is 9. Undo restores 22.5.

**Expected** — The release catalogue and `docs/guide/skinning/catalogue.json` describe arithmetic and skipping blanks in this dialog. Tell terminal readers these choices are absent and that Values alone clears prices opposite gaps. Skipping the blank would leave 14 before tax. Using the column as multipliers while skipping the blank would give 35. Both operations worked through the Python library.

**Reproduction** — 2/2 fresh folders, four new terminal sessions per folder. [menu.py](cases/prices27/menu.py) repeats the terminal checks using Python and pexpect. [skip.py](cases/prices27/skip.py) runs the comparisons with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. All seven saved copies matched between runs, including the control multiplying through the blank for 30. Desktop and browser unchecked.
