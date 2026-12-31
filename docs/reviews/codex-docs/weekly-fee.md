# Confirming 40 hours drops the weekly fee from 800 to zero while “40 hours?” stays TRUE

**High for billing by plan.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `c5ae92db9d107392081215c8ee7e35312d30ba49`.

1. Put the released CLI on PATH. In a fresh folder copy [contract.xlsx](cases/hours24/contract.xlsx) to book.xlsx. The three plans pay 600, 800 and 1,000 for 32, 40 and 48 hours. A2 and A6 were both entered as `40:00` with format `[h]:mm:ss`. B2 uses `=XLOOKUP(A2,A5:A7,B5:B7,0)`. The last argument means zero for an unlisted plan. C2 checks `=A2=A6`.
2. Follow the terminal introduction in `docs/user/README.md`. Run `dnacalc tui book.xlsx --locale en-US` in a 126×26 terminal. Press Down to A2, then F2. The editor offers `1/1/1900 4:00:00 PM`. Press Enter without typing, Ctrl+S and Ctrl+Q.
3. Run `dnacalc get book.xlsx A2 A6 B2 C2 --json` and `dnacalc diff book.xlsx`. Compare the [original print](cases/hours24/hours-contract.png) and [saved print](cases/hours24/hours-confirmed.png). Repeat on fresh copies with Escape in place of Enter and with direct entry of `40:00` instead of F2.
4. Isolate the effect of the editor’s wording with `dnacalc set contract.xlsx A2 '1/1/1900 4:00:00 PM' --out asdate.xlsx` and `dnacalc set contract.xlsx A2 40:00 --out ashours.xlsx`. Read the same four cells in both files.

| Entry | A2 stored | Fee | A2=A6 |
|---|---:|---:|---|
| Original, Escape or direct 40:00 | 1.6666666666666667 | 800 | TRUE |
| F2 and Enter or the editor’s date and time | 1.6666666666666665 | **0** | TRUE |

**Observed** — In [the confirmed file](cases/hours24/confirmed.xlsx) A2 now prints as a date in 1900. Its value changed by one step between representable numbers. A6 kept the original number. XLOOKUP takes the fallback and both formulas pass diff.

**Expected** — An untouched 40-hour entry should still match its plan. The terminal guide should warn that confirming elapsed hours as a calendar date can break an exact lookup even when an equality check succeeds. Use Escape to inspect, or enter the duration itself. There were no fractional seconds or midnight crossings in this example. Excel’s behavior on confirmation is unverified.

**Reproduction** — 2/2 independently generated workbooks with fresh processes for each of the three terminal and two CLI variants. Matching prints were identical. To repeat from scratch, install the Python 0.3.1 wheel in an empty folder with pexpect available and run [contract.py](cases/hours24/contract.py) then [verifyhours.py](cases/hours24/verifyhours.py) with Python 3.
