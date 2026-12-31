# Confirming a finish time moves it back almost a day and changes pay from 600 to −1,200

**Data loss in the Linux terminal.** linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, user and Linux guides at `c5ae92db9d107392081215c8ee7e35312d30ba49`. The time stays numeric throughout.

1. Put the released CLI on PATH. In a fresh directory copy [timesheet.xlsx](cases/finish24/timesheet.xlsx) to book.xlsx. It shows a shift on 31 December 2026 from 16:00 to 23:59:59.800. B3 rounds the hours to two decimal places. B5 multiplies by 75.
2. Following the terminal introduction in `docs/user/README.md`, run `dnacalc tui book.xlsx --locale en-US` in a 126×26 terminal. Press Right, then Down to select Finished in B2. Press F2. Compare the editor with the grid.
3. Type nothing. Press Enter, Ctrl+S and Ctrl+Q. Run `dnacalc text book.xlsx`, `dnacalc diff book.xlsx` and `dnacalc print book.xlsx --out book.png --dpi 125`.
4. Repeat from the original with Escape instead of Enter. On another fresh copy press Ctrl+Z immediately after Enter. To rerun all checks including the two earlier finish times, use `python3 timesheet.py` and `python3 confirm.py` in an empty folder with [the generator](cases/finish24/timesheet.py), [terminal script](cases/finish24/confirm.py), the released Python 0.3.1 wheel installed and pexpect available.

| Printed sheet | Finish on 31 December | Hours | Pay |
|---|---|---:|---:|
| [Original](cases/finish24/timesheet.png) | 23:59:59.800 | 8 | 600 |
| [Confirmed](cases/finish24/confirmed.png) | 00:00:00.000 | −16 | −1,200 |

**Observed** — F2 offers `12/31/2026 12:00:00 AM`. Confirming it replaces 46387.99999768518 with 46387 in [the saved file](cases/finish24/confirmed.xlsx). The clock rounds to midnight while the date stays on 31 December. Both formulas still pass diff. Escape and Undo each preserved the original amount. With 23:59:59.400 the fraction was lost but pay stayed at 600. With 23:59:59.000 the time was unchanged.

**Expected** — Confirming an untouched value should keep the timestamp and the eight hours. Even rounding to the nearest second would put midnight on 1 January. Readers using the terminal to review precise timestamps should be told to use Escape to leave an inspection. With the original value available, `dnacalc set book.xlsx B2 '12/31/2026 23:59:59.800' --out restored.xlsx` restored the exact serial and pay.

**Reproduction** — 2/2 independently generated sets, five fresh terminal sessions per set. Corresponding saves and printed crops matched byte for byte. The explicit CLI entry restored both files. This case uses ordinary English numeric dates. The [regional time issue](arrival-times.md) replaces times with text.
