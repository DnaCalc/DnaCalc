# Corner samples and far-tail scans of 2026-12-06 (lane fbl5)

Excel 16.0.20625.20142 through Touchstone; engine on dna-koderbot (Intel Haswell, hardware x87).
Scripts in this folder ask Excel and run the engine through a scratch probe
(`../bgrat-flush-residual-2026-12-06/fbl5_probe.rs.txt`, an example binary that calls any worksheet
function with hex arguments; `ts.py`, `eng.py`, `bank.py` in the same folder). Row files stay in
`dna-koderbot:~/codex-runs/fbl5/w`; differing rows are in `~/codex-runs/fbl5/bank-rows`.

## Three ways rows were found

1. **Corner samples** (`t1.py`, `r1.py`, `w1.py`): 20,000 to 40,000 random rows per function with
   log-uniform shapes and arguments pushed into tails. Any miss larger than a tie is read at once.
2. **Rows on which two forms differ** (`n1.py`, `n2.py`, `r6.py`): for a suspected binary64
   against x87 statement, scan a window of 4,096 doubles above a random start for an input where
   the two forms differ (a 64-bit result on a binary64 midpoint), freeze the rows, ask.
3. **Far-tail scan around DBL_MIN** (`s1.py`, `s3.py`, `s4.py`, `s5.py`): for each function and
   shape, bisect the engine's edge of the normal range in one argument, ask 40 to 80 rows around
   it, and compare kinds (normal, subnormal, zero, error, refused). 120 of 129 cases in the first
   three scans and 29 of 35 in the fourth were clean; six of the others were starts outside the
   normal range that turned out to agree.

## What they found (all landed, each with a test that failed first)

| Finding | Commit | Before -> after |
|---|---|---|
| BINOM.DIST(n-1, n, p, TRUE) is the beta unit-shape arm (`c1.py`, `c2.py`) | c62f5e990 | 12,252 -> 12,431 of 12,431 |
| NEGBINOM.DIST mass: stored x87 complement (`n1.py`, `n2.py`) | d3beff749 | 1,370 -> 1,500; 0 -> 231 frozen |
| BINOM.DIST.RANGE(n, p, s, n-1): #DIV/0! on a subnormal top tail (`r2.py`..`r6.py`) | 4fcc9c6e3 | 30,358 -> 32,011 of 32,012 |
| BINOM.DIST.RANGE: negative tail difference sums the masses (`r8.py`, `r9.py`) | 99dba9732 | 0 -> 24 of 24 |
| F.DIST(x, d1, 2, TRUE) publishes the subnormal power (`u1.py`) | d747a23d0 | 1,406 -> 2,999 of 2,999 |
| Student t one-tail subnormal is 0 (`t2.py`, `t3.py`) | d67934f60 | 9,473 -> 9,810 of 9,810 |
| Student t upper complement is the stored x87 difference | e2332a343 | 12,331 -> 12,337 of 12,338 |
| CONFIDENCE.NORM: stored x87 complement | 2937cf108 | 0 -> 300 of 300; 0 -> 45 frozen |
| T.DIST density below the normal range (`s2.py`) | 6079d7cc7 | 121 -> 280 of 280; 748 of 748 fresh |
| WEIBULL.DIST cumulative publishes subnormals (`s3.py`) | 1855602fc | 356 -> 880 of 881 |
| PV below the normal range is 0 (`s4.py`) | 15fa2505c | 3,068 -> 3,132 of 3,132 |

## What the Intel host cannot separate

Large-n BINOM.DIST masses (`e2.py`: 108 of 1,100,000 differ, 98 by 4 to 17 ulp), NEGBINOM.DIST near
the mode at large counts (`n3.py`: 33 of 300,000, all 4 ulp or more) and two BETA.DIST far-tail
rows (60 and 94 ulp; 2,000 random rows of the regime match) are the size of one ulp of a stored
exponent: an x87 logarithm that differs in its last bit between Intel and AMD. The fuzzer's
clusters C and G (1 to 3 ulp on AMD) are not visible here. Owners: dc-ymjf.7, dc-je54t.
