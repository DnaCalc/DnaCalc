# The atanh tail of Excel's `ln(1 + u)` helper (lane fbl1, 2026-12-04)

Beads dc-7me49, dc-j9k.91, dc-hywrk. Excel 16.0.20625.20142 through Touchstone. Engine commit
`b0e348c58`. The method is in `docs/research/last-bit-guide.md`, entries 41-45.

## What Excel computes

For `|u| < 3/8`: `q = st(2 + u)`, `v = st(u / q)`, `w = st(v v)`, then

    term = v
    for j = 1, 2, ...:  term = st(term * st(w * RN((2j - 1)/(2j + 1))));  tail = st(tail + term)

until a term no longer changes the stored tail; `S = st(v + tail)` and `ln(1 + u) = 2 S`. The
deviance series, `rlog1`, the F density's two logs and the payment functions' `ln(1 + rate)` use
the same tail.

## Evidence, in the order it was read

| Step | Rows | Result |
|---|---|---|
| Error profile of the old tail (80-bit power divided by `2j + 1`) on rows with the exact `v + tail` within 3 tail-ulps of a boundary (`gen.c`, `exp1.py`, `an2.py`) | 1,418 readable of 1,500 | Excel's tail equal in 66%, one ulp lower in 30%, two lower in 4%, higher in one row |
| Flips ordered by the first term's rounding residual (`feat.py`, `feat2.py`) | 103 tie rows | deficit centred on 2^-54 relative, spread half an ulp of `w/3` |
| First-term expression search (`fbl1_t1.c`) | 1,418 | `st(v * st(w * RN(1/3)))` 1,414; old form 1,336 |
| Stop rule (`exp2.py`): rows where dropping the last term changes `S` | 2,723 | Excel keeps terms down to 0.501 ulp: the rule is "sum unchanged" |
| Second-term search (`fbl1_t2.c`), then step forms (`fbl1_r3.c`) | 4,130 | ratio forms ahead; 24 forms within 4,110-4,126 |
| Rows on which the 24 forms disagree (`fbl1_gen2.c`, `exp3.py`), frozen SHA-256 `9804865f43a126da` | 3,000 | recurrence 3,000; next 2,575; old division 1,555 |
| End to end through the engine (`endtoend.py`) | 7,223 | 7,223 (before 5,683) |
| PMT(rate, 3, -1, 0, 0) at separating positive rates (`exp4.py`), frozen SHA-256 `6f8195bd4fbe11e6` | 481 | 481 (stored-power division 353) |
| Full witness bank, 506 functions | 4,794,330 | 4,793,753 -> 4,793,784; 12 functions gain, none loses |

`fbl1_hor.c` (Horner forms, 1,253 of 1,418) and `fbl1_full.c` (per-term `v * st(w^j * RN(1/(2j+1)))`,
4,116 of 4,130) are the two shapes that were tried and dropped on the way.

The Excel replies and frozen predictions are in `~/codex-runs/fbl1/w` on dna-firehorse
(`frozen_*.json`, `reply_*.json`); the differing rows are in `~/codex-runs/fbl1/bank-rows`
(BINOM.DIST 1,547, PMT 128).

## Not explained here

- GAMMADIST(a, a, 1, FALSE) on 4,000 fresh shapes in [1.05, 6): 3,998 match before and after
  (the Stirling step uses this logarithm); fab1's 6,000 near-tie shapes: 5,999. Owner dc-j9k.5.
- BETADIST(x, a, b) with `b <= 1`, `a >= 15`, `x` in [0.7, 0.98]: 3,990 of 4,000, all 1 ulp, the
  direct `bgrat` arm. Owner dc-7me49.
