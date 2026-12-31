# Copying due dates swaps the day and year and marks 1,200 overdue

**High for collections.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Skinning catalogue and terminal guidance at `40ddd1ca17fc219d951dcbf101d683804d859e50`. Tested with Japanese and Korean regional settings.

1. Put the released CLI on PATH in a fresh folder. Copy [invoices.xlsx](cases/due46/invoices.xlsx) to due.xlsx. All three invoices fall due in 2027. Columns D and E count the money due **before 1 January 2027** using the original dates and the transferred dates respectively.
2. Run `dnacalc tui due.xlsx --locale ja-JP` in a 126×26 terminal with clipboard support. Press Down and Shift+Down twice to select A2:A4. Press `/`, type `Apply Date Format` and press Enter. Press Ctrl+C, Escape and Ctrl+S. Wait for Saved and quit with Ctrl+Q.
3. Reopen with the same command. Press Ctrl+Home, Right and Down to B2. Use the **terminal’s own paste** to insert the three lines from step 2. Save and quit as before.
4. Run `dnacalc get due.xlsx A2 B2 A3 B3 A4 B4 D5 E5 --locale ja-JP`, `dnacalc diff due.xlsx --locale ja-JP` and `dnacalc print due.xlsx --locale ja-JP --out due.pdf`. Check the [saved result](cases/due46/ja-JP-short.xlsx).
5. Repeat from fresh copies with `ko-KR` and `en-US`. For two controls, omit Apply Date Format to [keep year first](cases/due46/ja-JP-iso.xlsx), or press Right and Ctrl+V immediately after Ctrl+C to [paste inside the sheet](cases/due46/ja-JP-internal.xlsx) and omit step 3.

| Due | Text copied under ja-JP and ko-KR | Date stored in B | Now overdue |
|---|---|---|---:|
| 4 March 2027 | 4-3-27 | 27 March 2004 | 750 |
| 3 April 2027 | 3-4-27 | 27 April 2003 | 450 |
| 27 April 2027 | 27-4-27 | 27 April 2027 | 0 |

**Observed** — The command produces day-month-year text with numeric months. On paste the first number becomes the year and the last becomes the day. The third date survives because those numbers coincide. The PDF shows **0** originally overdue and **1,200** now overdue. All eight formulas pass diff. Both controls and the US transfer kept every deadline.

**Expected** — The catalogue entry for `grid.format-date` promises a regional short date. The project's regional observations in `docs/research/locale-regions-2026-12-23/README.md` give year-month-day order for Japanese entry. Section 2 of `docs/design/front-end/TERMINAL_APP.md` explains that terminal paste brings in text. It should warn that the date command can put the day where entry expects the year in the same region. Keep `yyyy-mm-dd` for these text transfers or use internal paste. The equivalent [Excel command](excel-questions.md) is unchecked.

**Reproduction** — 2/2 fresh directories per route. With Python 3 and the release wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`, run [bills.py](cases/due46/bills.py) and [dates.py](cases/due46/dates.py). The latter uses pexpect to send the exact clipboard text between private terminals. Verified 30 sessions, 18 saved workbooks, 18 PDFs and 144 matching formula checks.

## Only the 27th of each month survives a year of transfers

Run [schedule.py](cases/due46/schedule.py) with the same setup. It makes a calendar with one row per day in 2027, applies the same command and transfers A1:A365 into B1:B365. Compare the two columns after reopening.

In both ja-JP and ko-KR, **353 of 365 dates changed**. The 27th of each month survived. The 30th and 31st became dates in 1930 and 1931 respectively. Every date kept its month. All 365 survived both internal paste and transfer as year-first text. The US control preserved all 365 dates by all three routes.

Reproduced in 2/2 further runs, with 30 fresh terminal sessions. Verified all 6,570 transferred dates against the saved worksheet XML.
