# The terminal App says one order remains but cannot show its hold on 40 units

**Dead end for someone dispatching from the App.** The worksheet and PDF keep the order. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`.

1. Put the released CLI on PATH. In a fresh folder with [single.xlsx](cases/packing43/single.xlsx) and [single.json](cases/packing43/single.json), run `dnacalc skin validate single.json --workbook single.xlsx`. Its one table binds to Sheet1!A1:C201. Row 1 has the headings. Orders 1–199 say Send. Order 200 says HOLD.
2. Run `dnacalc tui single.xlsx --app` at 110 columns by 24 lines. Follow the **PgDn more** hint. Press Page Down 14 times. Look for the final order and press Ctrl+Q.
3. Run `dnacalc tui single.xlsx`. Press Ctrl+G, type `C201`, press Enter and check the row. Quit with Ctrl+Q. Run `dnacalc get single.xlsx A201 B201 C201 --json` and `dnacalc print single.xlsx --out orders.pdf`. Check page five.
4. Repeat with [split.xlsx](cases/packing43/split.xlsx) and [split.json](cases/packing43/split.json), then [body.xlsx](cases/packing43/body.xlsx) and [body.json](cases/packing43/body.json). Each has the same worksheet. Try the App at 110×220 too, enough lines for every row.

| Validated App table ranges | End of the list |
|---|---|
| A1:C201 | Order 199, 10, Send, then “and 1 more rows” |
| A1:C101 and A102:C201 | Order 200, 40, **HOLD** |
| A2:C201, omitting the headings | Order 200, 40, **HOLD** |

**Observed** — All bindings pass. The first App stops scrolling at the message. Even at 220 lines with space below it, there is no way forward using Page Down. The grid, get and all six PDFs show the final hold.

**Expected** — The Apps section in `docs/user/README.md` describes results for people who need no worksheet. The skinning guide describes a table as a window over rows. Section 2 of `docs/design/front-end/TERMINAL_APP.md` lists tables as supported. Authors need to know that the terminal requests at most 200 rows per table, including any heading inside the range. The limit appears deliberate (`TABLE_ROWS` in `apps/dna-terminal/src/app.rs`). The instructions should say that Page Down scrolls only those rows. Split longer lists into separate ranges or check the rest in the grid.

**Reproduction** — 2/2 fresh folders, 12 App sessions and six grid sessions. Checked all 200 orders in each PDF. [dispatch.py](cases/packing43/dispatch.py) makes the examples with Python 3 and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. [readlist.py](cases/packing43/readlist.py) checks both heights with pexpect. Browser and desktop unchecked.
