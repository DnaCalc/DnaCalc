# A blank final shift leaves two old hours on the invoice

**High for billing.** The terminal transfer raises a three-hour bill from 225 to 375. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.

1. In a fresh folder put the release CLI on PATH. Copy [hours.xlsx](cases/times28/hours.xlsx) and [invoice.xlsx](cases/times28/invoice.xlsx) there. Copy invoice.xlsx to last.xlsx. The invoice has two hours pencilled in for each of three days at 75 per hour. The timesheet has two hours on Monday, one on Tuesday and none on Wednesday.
2. In a 120×24 terminal with clipboard support run `dnacalc tui hours.xlsx`. Press Right, Down, Shift+Down twice to select B2:B4 including the empty Wednesday. Press Ctrl+C and quit with Ctrl+Q.
3. Run `dnacalc tui last.xlsx`. Press Right and Down to B2. Use the terminal's own paste command. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc get last.xlsx B2 B3 B4 B5 C5`, `dnacalc diff last.xlsx` and `dnacalc print last.xlsx --out last.pdf`. On a fresh copy repeat with both columns A2:B4 and paste at A2. Also try the Zero column C2:C4 at B2.
5. For a test without a desktop clipboard run `python3 week.py` with [week.py](cases/times28/week.py), pexpect and both originals. It sends the exact text from each private source terminal to a fresh destination terminal. It also tries an internal copy from D2:D4 of the invoice to B2 with Ctrl+C and Ctrl+V.

| Transfer | Hours saved for Monday to Wednesday | Printed charge |
|---|---|---:|
| [Actual hours only](cases/times28/last.xlsx) | 2, 1, **2** | **375** |
| [Day labels and hours](cases/times28/labels.xlsx) | 2, 1, blank | 225 |
| Explicit zero on Wednesday | 2, 1, 0 | 225 |
| Internal copy | 2, 1, blank | 225 |

**Observed** — The single column sends `2\r\n1\r\n`. The paste replaces only the first two entries. A blank at the beginning or in the middle clears the corresponding old entry. Undo restores 450 and Redo returns to 375. All six formulas pass diff in every copy.

**Expected** — Section 2 of `docs/design/front-end/TERMINAL_APP.md`, linked from MAKE_A_VIEW, describes copying and pasting terminal text. A final line ending is ambiguous. Readers moving a column between workbooks need to know it can leave the last old value in place. Include the day labels, enter an explicit zero when appropriate or check the last destination cell against the source before billing.

**Reproduction** — 2/2 fresh directories, each with 15 independent terminal sessions. All saved workbooks matched between runs and the text agreed on all eight pairs of PDFs. [make.py](cases/times28/make.py) creates the two originals with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.
