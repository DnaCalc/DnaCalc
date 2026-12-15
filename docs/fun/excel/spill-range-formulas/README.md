# Spill Range without VBA

The game from `../spill-range-vba`, as formulas only: an `.xlsx` with no macros.

- **One circular cell.** `Engine!B5` holds the whole game as text and works out the next state from its own last value
  (iterative calculation, one iteration). Everything else reads that cell.
- **F9 is the engine, the clock is real.** Pieces fall by `NOW()`, so holding F9 does not make them faster.
- **The selected cell is the joystick.** `CELL("row")` and `CELL("col")` without a reference report the selected cell when
  Excel calculates. The piece goes to its column; up turns the piece, down drops a row, reaching row 20 drops it all.
- **One spill.** `A1` spills the whole well. Colours are conditional formats on the map at `Engine!E6`.
- **A real `#SPILL!`.** `Engine!B6` is a blocked `SEQUENCE(2)`; the game shows its error when a piece has no room.

Excel takes the iteration setting from the first workbook opened. If another one is already open, turn on
File > Options > Formulas > Enable iterative calculation.

`names.txt` has the named LAMBDAs, `build.ps1` builds the workbook in Excel, `make-play.py` writes a skilled game and
`check-trace.py` replays what Excel did against a separate model of the rules.
