# Copying a closure date moves it back a century and adds a late fee of 75

**High for billing.** A gap in the terminal and library guides at `1f58442364ba29018e67f290ee02708e8a335cf1`. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c` and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. The two-digit year convention may be intentional.

1. Put the released CLI on PATH and [blank.xlsx](cases/closed37/blank.xlsx) in a fresh folder. Billing allows one working day from 30 January. The office closes on 31 January in both 2029 and 2030. Both payments arrive on 1 February. Column B supplies the closure list for WORKDAY.
2. Following section 2 of `docs/guide/LINUX.md`, run `dnacalc set blank.xlsx A2 '31 Jan 2029' A3 '31 Jan 2030' --out words.xlsx`. Copy words.xlsx to bill.xlsx.
3. In a 110×24 terminal with clipboard support run `dnacalc tui words.xlsx --locale en-US`. Press Down, Shift+Down, Ctrl+C and Ctrl+Q. Run `dnacalc tui bill.xlsx --locale en-US`. Press Right and Down to B2. Use the **terminal's own paste**. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc get bill.xlsx A3 B3 D3 E4 F3`, `dnacalc diff bill.xlsx` and `dnacalc print bill.xlsx --out bill.pdf`. Compare the two dates and Off year on the same row.
5. On a fresh copy of words.xlsx do the copy and paste in one session. After Ctrl+C press Right, Ctrl+V, Escape, Ctrl+S and Ctrl+Q. Separately repeat steps 2–4 with `2029-01-31` and `2030-01-31` as the two inputs.

| Transfer | Printed A3 and B3 | Year in B3 | Due | Total fees |
|---|---|---:|---|---:|
| [Terminal text](cases/closed37/words-terminal.xlsx) | Both 31-Jan-30 | **1930** | 31 Jan 2030 | **75** |
| [Internal paste](cases/closed37/words-internal.xlsx) | Both 31-Jan-30 | 2030 | 1 Feb 2030 | 0 |
| Retype the two original dates in B | Both 31-Jan-30 | 2030 | 1 Feb 2030 | 0 |
| [ISO input, terminal text](cases/closed37/iso-terminal.xlsx) | Both 1/31/2030 | 2030 | 1 Feb 2030 | 0 |

**Observed** — Both original years were typed in full. DNA Calc chose the short format itself and sent `31-Jan-29` and `31-Jan-30` to the terminal. The first date survives. The second changes from 47514 to 10989. All nine formulas pass diff, including the fee for missing a deadline on a closed day.

**Expected** — Both invoices should allow payment on 1 February. Section 2 of `docs/design/front-end/TERMINAL_APP.md` distinguishes whole cells from terminal text. Readers also need to know that using month names can remove the century from clipboard text even with four year digits in the original entry. Use internal paste within a workbook. For text transfer show all four year digits first.

**Reproduction** — 2/2 fresh folders per route. [move.py](cases/closed37/move.py) with Python 3 and pexpect runs all six transfers beside blank.xlsx, passing the exact text between private terminals. [template.py](cases/closed37/template.py) creates blank.xlsx with the released wheel.

**Library check** — Install the local packages following `docs/guide/libraries/python.md` and `javascript.md`. Beside blank.xlsx run [transfer.py](cases/closed37/transfer.py) with Python 3 and [transfer.mjs](cases/closed37/transfer.mjs) with Node. Each enters the original dates and feeds Range.Text to the other column. Both entry and VALUE read 1930. Setting the source format to `d-mmm-yyyy` first preserves 2030 and eliminates the fee. Repeated in 2/2 independent installations per language. Across terminal and library checks I verified 24 saved workbooks, 24 PDF pages and 216 formula results.

**Thirty-year schedule** — Run [years.py](cases/closed37/years.py) with the wheel and English month names. It enters the last day of every month from January 2027 through December 2056 with the year in full. Copying Range.Text back through entry moved **324 of 360 dates** back exactly 100 years. All 36 dates before 2030 survived. Formatting the year with four digits first or copying Value2 within the same workbook kept all 360. The counts matched in both the 1900 and 1904 calendars in both installations.
