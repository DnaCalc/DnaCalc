# Pressing F2 then Enter erases delivery times and cuts the bonus from 75 to zero

**Data loss in the Linux terminal.** linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `727c33869171a7d238b0bc2cc313a6e38e618a57`. No replacement text, clipboard or macro involved.

1. In a fresh directory put the released CLI on PATH and copy [arrivals.xlsx](cases/arrivals/arrivals.xlsx) to book.xlsx. The four deliveries arrive at 08:30, 08:15, 08:00 and 09:15. Each arrival by 09:00 earns 25. B6 counts numeric times, B7 counts qualifying deliveries and B8 pays the bonus.
2. Follow the terminal introduction in `docs/user/README.md`. Run `dnacalc tui book.xlsx --locale fi-FI` in a 110×24 terminal. From A1 press Right and Down to B2. Press F2, type nothing and press Enter. Save with Ctrl+S and leave with Ctrl+Q.
3. Run `dnacalc text book.xlsx` and `dnacalc diff book.xlsx --locale fi-FI`. Check B2 and B6:B8. Repeat on a fresh copy, pressing F2 and Enter on all four arrivals in turn. Enter advances to the next row.
4. On two more fresh copies, cancel the first edit with Escape, then try all four confirmations with `--locale en-US`. Alternatively run [confirm.py](cases/arrivals/confirm.py) with Python 3 and pexpect beside arrivals.xlsx. [arrivals.py](cases/arrivals/arrivals.py) recreates the input with the Python 0.3.1 wheel.

| Saved file | Numeric times | By 09:00 | Bonus |
|---|---:|---:|---:|
| [Original print](cases/arrivals/arrivals.png) | 4 | 3 | 75 |
| [Confirm B2](cases/arrivals/first.xlsx) | 3 | 2 | **50** |
| [Confirm all four](cases/arrivals/confirmed.xlsx) | 0 | 0 | **0** |
| Cancel with Escape, or confirm all in en-US | 4 | 3 | 75 |

**Observed** — The first confirmation replaces the time in B2 with the literal text `8.30.00 ap.`. The [first print](cases/arrivals/first.png) shows it aligned differently from the remaining times. After [all four](cases/arrivals/confirmed.png), COUNT and COUNTIF both give zero. All three formulas pass diff each time.

**Expected** — Accepting an untouched time should preserve its value. The terminal instructions linked from MAKE_A_VIEW describe Excel's keys. Readers need a warning that the terminal can write the editor's localized wording back as text, even in a cell it just displayed as a time. Use Escape to leave an inspection. Checking COUNT before saving exposed the loss here.

**Reproduction** — 2/2 fresh folders per variant, eight independent terminal sessions in total. Corresponding XLSX files and prints were byte-identical. The guide’s Python entry route stored all four original times correctly in both runs.

**Other regions** — Repeat step 3 on the original file using each of `ja-JP`, `ko-KR`, `zh-CN` and `tr-TR` in place of `fi-FI`. All four times became text in 2/2 new terminal sessions per region. The first time in Japanese became `8:30:00 午前`. The bonus was zero and all three formulas passed in all eight files. I have no Excel comparison for these regional settings.
