# Checking one loan formula twice records three score checks for one quote

**Confusion for scripts logging or paying per lookup.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides in `docs/guide/libraries` at `727c33869171a7d238b0bc2cc313a6e38e618a57`.

1. Start in a new folder with the released wheel or npm package installed as in the language guide. Run [checks.py](cases/score-checks/checks.py) with Python 3 or [checks.mjs](cases/score-checks/checks.mjs) with Node.
2. The scripts register the guide's RATE_FOR, recording each score it receives. Make a standalone formula for `=RATE_FOR(712)`. At this point the log is empty.
3. Follow “For an agent or a script” in the common README. Read `preview.problems` before making the workbook. Check the log, then put the formula in B3 of the example loan and read the payment. Compare with fresh engines doing zero and two checks.
4. Check `=RATE_FOR(A1)` with A1 still empty, then try `=RATE_FOR(712` in another engine. For these two checks make no workbook at all.

| Reads of problems | Scores before creating the workbook | Scores after one quote |
|---:|---|---|
| 0 | None | 712 |
| 1 | 712 | 712, 712 |
| 2 | 712, 712 | 712, 712, 712 |

**Observed** — Each check of the valid formula returns an empty list and runs the registered function again. All three payments are correct at 2,289.67. Checking the blank input sends zero to the Python function with its float annotation and null to JavaScript. The missing parenthesis gives a diagnostic without a call.

**Expected** — Readers using the recommended check need to know it evaluates the formula, including their own functions, even if they never ask for a value. Keep logging of completed quotes and any one-time actions outside these functions. The extra calls here all precede the first workbook write, separate from [calls during editing](early-calls.md).

**Reproduction** — 2/2 fresh folders and processes per language, with five independent engines per run. The score log was held in memory. No paid service was used.
