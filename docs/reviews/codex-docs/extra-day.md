# Confirming the start of a one-day hire doubles the charge from 375 to 750

**Data loss in the terminal App.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. App inputs in `docs/guide/skinning/src/part3.html` and terminal introduction in `docs/user/README.md` at `40ddd1ca17fc219d951dcbf101d683804d859e50`.

1. Put the released CLI on PATH in a fresh folder with [hire.xlsx](cases/hire45/hire.xlsx) and [hire.json](cases/hire45/hire.json). Run `dnacalc skin validate hire.json --workbook hire.xlsx`. All four bindings pass. The hire runs from 08:00 on 24 December 2026 to 08:00 the next day. Each day or part day costs 375.
2. Run `cp hire.xlsx confirm.xlsx` and `dnacalc tui confirm.xlsx --app` in a 126×26 terminal. Read Days and Due. With Out selected, press Enter. The field shows `46380.333333333336`. Type nothing and press Enter again.
3. Press Ctrl+S, wait for Saved and press Ctrl+Q. Run `dnacalc get confirm.xlsx B2 B3 B4 B6 --json`, `dnacalc diff confirm.xlsx` and `dnacalc print confirm.xlsx --out confirm.pdf`. Compare with `dnacalc print hire.xlsx --out hire.pdf`.
4. Repeat with [batch.xlsx](cases/hire45/batch.xlsx) and [batch.json](cases/hire45/batch.json). After the two Enter presses use End, Shift+Tab and Enter to Apply before saving. For a grid control use a fresh copy of hire.xlsx without `--app`. Press Right, Down, F2 and Enter, then save and quit.

| Action | Stored start | Days in B4 | Printed due |
|---|---:|---:|---:|
| Original or grid confirmation | 46380.333333333336 | 1 | 375 |
| [App confirmation](cases/hire45/sample-confirm.xlsx) or Apply | 46380.3333333333 | 1.0000000000363798 | **750** |
| Escape instead of second Enter, or Ctrl+Z after it | 46380.333333333336 | 1 | 375 |

**Observed** — The App and PDF still show the same two dates and times and **1.00** days. The start has moved back about three microseconds. B4 subtracts the start from the return, and `=CEILING(B4,1)*B5` charges a second day. Both formulas pass diff. Typing `12/24/2026 08:00` directly into the selected field and pressing Enter preserved 375.

**Expected** — Confirming a field without changing it should keep the original day and price. The skinning guide explains when Enter and Apply write inputs. It should warn that in the terminal even an untouched date can be written back as a shorter number. Use Escape for inspection. For bookings recorded to whole seconds, rounding the elapsed seconds before counting days also preserved the bill.

**Reproduction** — 2/2 independently generated sets, fresh processes for all six actions per set. The worksheet XML and printed text matched across both sets of seven workbooks. For an automated check, run `python3 review.py` with [review.py](cases/hire45/review.py), pexpect and both original workbooks in a fresh directory. To create the originals from scratch, run `python3 hire.py` first with [hire.py](cases/hire45/hire.py) and the Python wheel from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

**Separate conversion check** — [day.py](cases/hire45/day.py) uses Python's `book.enter` to enter 96 one-day hires starting every 15 minutes. Re-entering just the start as its decimal serial doubled **64 of 96** charges in each of two runs. Both controls gave 375 throughout. One used the calendar entries directly. The other rounded elapsed time to the nearest second after re-entry. This check uses the library without the terminal.
