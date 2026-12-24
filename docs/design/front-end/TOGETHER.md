# Several people in one workbook: an experiment

Written 2026-12-24, after an evening's trial on the branch `claude/together`. It is not planned work: concurrent
editing and the hosted service it needs are on the Futures list.

## Try it

    dnacalc serve --assets <page folder> --together [--open <file>]     one workbook for everybody who opens the address
    dnacalc serve --assets <page folder> --game --robot                 "Make the number", a race played with formulas
                  --show Ada,Ben                                        opens a browser window for each name

It listens on this computer only. Each person has a name and a colour. Everybody sees the others' selections, mouse
pointers and what they are typing, before Enter. A click on a name goes to that person's cell.

In the game the move is a formula that makes a target from six tiles. The deal, the check of each move and the score are
worksheet formulas (`number-race.xlsx`). The program writes only the clock, the names, the number of the round, when an
answer came and the points of a finished round. It can also sit in as a player.

## What was there already

The engine, the skin host and the contract are unchanged. The experiment is one file beside `serve.rs`, the game, and a
script that draws over the page.

- **A window for each person.** `HostRuntime::open_window` and `SkinHost::attach_window`, made for Excel's New Window,
  give each connection its own selection, scroll place and active sheet on one workbook.
- **One line of edits.** One thread owns the workbook, so edits already come one after the other.
- **Every page sees every change.** A connection that finds a newer revision without knowing what was written reads its
  view again. That is right, if not thrifty.
- **Refusing an edit made on an old picture.** `Batch.base` already does this. The experiment drops the base when only
  cells were written since, so the last Enter wins, and keeps it once rows, columns or sheets have moved.

## What was measured

An unoptimised build, on a four-core cloud machine that was also compiling:

- Three people typing at once: 36 edits in 8.7 s, none lost, the same sum on all three screens.
- From Enter in one window to the value in another: 112 to 205 ms over eight tries.

## What the real thing needs

1. **Undo per person, in the engine.** Undo is one stack for the workbook. The experiment takes back a person's own typed
   entries by entering the old text again, and leaves cells that somebody else has changed since. Formats, inserted rows
   and pastes can be taken back only while nobody has done anything after them. A number format that came with an entry
   stays. The page also still announces the workbook's last step, whoever made it.
2. **Edits that move with the sheet.** Somebody who is typing while another person inserts a row above is told to start
   again. An edit has to be carried over the rows and columns that moved. This is the hard part, and the reason most
   systems like this have a theory behind them.
3. **People in the contract.** Who is here, where, and what they type travels beside the contract now, on a mark of its
   own (`@room`), and a script finds the cells in the page's table. It should be a query, drawn by the grid.
4. **A place where workbooks live.** The workbook is in memory and gone when the server stops. There is no sign-in, no
   permission and no saving by itself, and opening another file is refused.
5. **What was changed, passed on.** Each connection should learn which cells another one wrote, rather than read its
   view again. That matters with large sheets and many people.
6. **Macros and add-ins.** They act on the active window. With several people it has to be decided whose that is.
   This was not tried.
