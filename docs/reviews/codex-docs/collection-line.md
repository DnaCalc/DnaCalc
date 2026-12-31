# Pasting one delivery instruction into the App drops “Collect” and cuts the bill from 125 to 25

**High for order entry.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `c5ae92db9d107392081215c8ee7e35312d30ba49`.

1. Put the released CLI on PATH. In a fresh directory put [delivery.xlsx](cases/delivery25/delivery.xlsx) and [delivery.json](cases/delivery25/delivery.json). Run `dnacalc skin validate delivery.json --workbook delivery.xlsx`. All three bindings pass. B1 is a template containing Monday and Collect on separate lines. B2 contains Tuesday and Collect. The bill adds 100 for collection and 25 for Monday.
2. Follow the terminal introduction in `docs/user/README.md`. In a 120×28 terminal supporting clipboard writes, run `dnacalc tui delivery.xlsx`. Press Right to select B1, Ctrl+C, Escape, Ctrl+Q. This copies one cell.
3. Copy delivery.xlsx to app.xlsx. Run `dnacalc tui app.xlsx --app`. Press Tab to reach Instructions. Use the terminal's own paste command, then Enter, Ctrl+S and Ctrl+Q.
4. Copy the original to grid.xlsx. Run `dnacalc tui grid.xlsx`. Press Right and Down to B2, use the same terminal paste, then Ctrl+S and Ctrl+Q. For a repeatable check without a desktop clipboard, run `python3 delivery.py` with [delivery.py](cases/delivery25/delivery.py), the starting workbook and pexpect in a fresh folder. It replays the program's own clipboard bytes and two plain text controls.
5. Run `dnacalc text app.xlsx`, `dnacalc diff app.xlsx` and `dnacalc print app.xlsx --out app.pdf`. Repeat with grid.xlsx and compare Instructions and Bill.

| Destination and input | Saved B2 | Bill |
|---|---|---:|
| [App, copied cell](cases/delivery25/app.xlsx) | `"Monday` including the opening quote | **25** |
| [Grid, same copied cell](cases/delivery25/grid.xlsx) | Monday and Collect on separate lines | 125 |
| App, same lines without the surrounding quotes | Monday | **25** |
| App, one line | Monday Collect | 125 |

**Observed** — The terminal sends both lines inside quotes. The App accepts just the first line without warning. The original collection instruction disappears. Both PDFs agree with the saved cells. All three formulas pass diff in each file.

**Expected** — Section 2 of `docs/design/front-end/TERMINAL_APP.md`, linked by MAKE_A_VIEW, describes pasting text from the terminal. A single copied cell should keep both lines, or the field should warn that part will be discarded. The guide should tell readers to paste a multi-line cell into the grid, or join the lines before pasting into an App field. Editing an existing two-line field in the App preserved both lines.

**Reproduction** — 2/2 independently generated workbooks in fresh directories, with a new terminal for each copy and paste test. The corresponding files had identical contents inside the ZIPs. Desktop and browser unchecked.

## A one-line item loses its handling charge when the App keeps the clipboard quotes

**High for dispatch.** Same Linux release. Guides at `073564bf387cde6b0e2d772daeb3bdb480598a6e`.

1. Start in an empty directory with the CLI on PATH and [live.xlsx](cases/pipe48/live.xlsx), [live.json](cases/pipe48/live.json), [batched.xlsx](cases/pipe48/batched.xlsx) and [batched.json](cases/pipe48/batched.json). Freight is 85 plus handling. B3 uses `=XLOOKUP(B1,D2:D3,E2:E3,0)` to apply 290 extra for either large pipe on the list.
2. Run `dnacalc skin validate live.json --workbook live.xlsx`. Run `dnacalc tui live.xlsx` in a 126×26 terminal supporting clipboard writes. Press Ctrl+G, type `D2`, press Enter, Ctrl+C and Ctrl+Q. This copies the single item `Pipe 2"`.
3. Copy live.xlsx to order.xlsx. Run `dnacalc tui order.xlsx --app`. At Item use the terminal's paste command. Press Enter, then Ctrl+S, wait for Saved and press Ctrl+Q. For batched.xlsx, after Enter press End, Shift+Tab and Enter to Apply before saving.
4. Run `dnacalc get order.xlsx B1 B3 B4`, `dnacalc diff order.xlsx` and `dnacalc print order.xlsx --out order.pdf`. Compare a fresh copy in the grid without `--app`. Press Right to B1 and paste the same text, save and quit.
5. On fresh copies try typing the seven characters directly in Item and copying the metric description from D3. [transfer.py](cases/pipe48/transfer.py) runs the comparisons with Python 3 and pexpect, replaying only the bytes from the private terminals.

| How Item was entered | Saved B1 | Handling | Printed freight |
|---|---|---:|---:|
| Pasted in [live](cases/pipe48/live-paste.xlsx) or [batched](cases/pipe48/batched-paste.xlsx) App | `"Pipe 2"""` | 0 | **85** |
| Pasted in [grid](cases/pipe48/live-grid.xlsx) or typed in either App | `Pipe 2"` | 290 | 375 |
| Metric item pasted in either App | `Pipe 50 mm` | 290 | 375 |

**Observed** — The clipboard text surrounds the item with quotes and doubles the inch mark. The App stores all ten characters as the item. The lookup takes its ordinary-freight fallback. All three bindings validate and both formulas pass diff.

**Expected** — The same single cell should reach Item in either view. The terminal guide should explain that the App takes the first line literally, including the extra quotes used to transport one cell. Even for one-line descriptions containing inch marks, use the grid for the paste or type the item directly in the App.

**Reproduction** — 2/2 fresh directories and wheel installations. [freight.py](cases/pipe48/freight.py) makes the two forms with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Verified 20 terminal sessions, 16 PDF contents and 32 formula matches.
