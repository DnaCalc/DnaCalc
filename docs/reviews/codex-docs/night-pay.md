# Copying an overnight shift more than doubles its pay from 562.50 to 1,260

**High for payroll.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Terminal and command line guides at `073564bf387cde6b0e2d772daeb3bdb480598a6e`.

1. Put the released CLI on PATH in an empty directory. Copy [night.xlsx](cases/night47/night.xlsx) to transfer.xlsx. Both rows use `hh:mm` in B and C. Column D counts the readings, E calculates hours across midnight with `=ROUND(MOD(C2-B2,1)*24,2)` in row 2 and F pays 75 per hour.
2. Run `dnacalc tui transfer.xlsx --locale fi-FI` in a 120×24 terminal with clipboard support. Press Right, Down and Shift+Right to select B2:C2. Press Ctrl+C and Escape. Press Down to B3 and use the terminal's own paste. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get transfer.xlsx B2 C2 B3 C3 D3 E3 F3 --locale fi-FI`, `dnacalc diff transfer.xlsx --locale fi-FI` and `dnacalc print transfer.xlsx --locale fi-FI --out transfer.pdf`.
4. Repeat on fresh copies, first pressing Down and Ctrl+V immediately after Ctrl+C for an internal paste, then using the terminal paste with the dots changed to colons. For a separate check run `dnacalc set night.xlsx B3 22.45 C3 06.15 --locale fi-FI --out entered.xlsx` and inspect F3.

| Transfer | Printed start and finish | Readings | Hours | Pay |
|---|---|---:|---:|---:|
| Recorded shift | 22.45 to 06.15 | 2 | 7.5 | 562.50 |
| [Terminal paste](cases/night47/transfer.xlsx) | 10.48 to 03.36 | 2 | 16.8 | **1,260** |
| [Internal paste](cases/night47/internal.xlsx) | 22.45 to 06.15 | 2 | 7.5 | 562.50 |
| [Paste with colons](cases/night47/colon.xlsx) | 22.45 to 06.15 | 2 | 7.5 | 562.50 |

**Observed** — The clipboard carries both complete times as printed, `22.45` and `06.15`. Paste and set store 22.45 and 6.15 days. Their fractional parts represent 10:48 and 03:36. All six formulas pass diff. Undo clears the pasted pair and Redo brings back 1,260. With en-US the clipboard uses colons and pay stays at 562.50.

**Expected** — Moving both readings within the same region should preserve a seven-and-a-half-hour shift. Section 2 of `docs/design/front-end/TERMINAL_APP.md` explains that the terminal exchanges text. The Linux guide should warn that periods displayed between hours and minutes can be read as decimal points even in time-formatted cells. Use internal paste or supply the times with colons. Counting numbers alone cannot catch this. [Excel's interpretation](excel-questions.md) is unchecked.

**Reproduction** — 2/2 fresh folders per route. [night.py](cases/night47/night.py) recreates the source with the Python wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Run [move.py](cases/night47/move.py) with Python 3 and pexpect beside it to replay the exact clipboard text in private terminals. Verified 14 PDFs and 84 matching formulas. With Apply Time Format before copying, the added Finnish AM and PM markers instead gave [text readings](arrival-times.md) and a visible #VALUE! error.

## Midnight was the only time preserved in a full day

In a fresh folder with the same wheel, CLI and pexpect, run [minutes.py](cases/night47/minutes.py). It creates a column of all 1,440 whole minutes from 00:00 to 23:59, formats both columns as `hh:mm`, selects A1:A1440 with Ctrl+G and transfers it to B1.

Under fi-FI, **COUNT gave 1,440 but 1,439 clock times changed**. Only midnight survived. For example, every reading ending in .45 now showed 10.48. The saved values were the displayed digits interpreted as decimal days. Internal paste, replacing dots with colons before pasting, and en-US text transfer each preserved all 1,440 readings.

Reproduced in 2/2 further folders with eight fresh terminal sessions. Checked the clipboard lines and all 11,520 destination cells in the saved worksheet XML.
