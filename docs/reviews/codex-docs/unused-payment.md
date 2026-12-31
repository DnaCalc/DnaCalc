# The payment explanation stops on a fallback the loan never needed

**Dead end for a script producing a report.** Documentation gap in `docs/guide/libraries/python.md` and `javascript.md` at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`. Linux x64, Python 3.14.4 and Node 25.8.1, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In an empty folder install the released wheel or npm archive following the corresponding guide. Run [fallback18.py](cases/fallback/fallback18.py) with `python3 fallback18.py` or [fallback18.mjs](cases/fallback/fallback18.mjs) with `node fallback18.mjs`. The scripts catch the formatting error so the next comparison can run.
2. Start with the guide's 250,000 loan over 240 months and change the rate to 0.115. Use its loop over `book.steps("B4")` to print the payment calculation.
3. Keep the previous payment of 2300 in D4. Change B4 to `=IFERROR(PMT(B3/12, B2, -B1), D4)`. Read B4 and repeat the same loop. Check the step after the full IFERROR result.
4. Repeat with the number 2300 in place of the reference D4. To check the [saved middle case](cases/fallback/fallback.xlsx) separately, run `dnacalc get fallback.xlsx B4 D4 --json`.

**Observed** — B4 gives 2,666.07 in all three cases. With the fallback cell, the loop prints the whole result, then tries to format one more step for D4. Python raises `TypeError` because `_Missing` has no rounding method. JavaScript tries to read `toFixed` on `undefined`. The original formula and the literal fallback both finish normally. D4 really contains 2300.

**Expected** — The instructions for explaining a number should say that the loop assumes every step is numeric. A skipped branch can appear after the answer even if every cell involved contains a number. The JavaScript declarations mention this meaning of undefined. The guides should show readers how to recognize an unused step with `dnacalc.Missing` or `undefined` before formatting, and to read B4 for the result instead of assuming the last step holds it. Skipping the fallback is correct.

**Reproduction** — 2/2 fresh installations and processes per language. The CLI matched the stored payment in all four saved files. This time the steps call succeeds. The failure is in the example's printing loop.
