# Deferred pro-9 experiments asked as held-out checks (dc-6332.13)

Lane pt9a, 2026-12-08. Excel 16.0.20625.20174 through Touchstone against the engine at master
(calc_func::invoke probe). Scripts and Excel's answers in `pro9-deferred-checks-2026-12-08/` (the engine
gave the same answer on every row, so no bank rows).

| Experiment | Calls | Differences |
|---|---|---|
| Answer 10 E9: F.TEST(S_k, S_l), k != l = 1..15, S_k = 2k+1 values of mean 0 and sample variance exactly 1 (every call an exact tie); FDIST(1, 2k, 2l) and F.DIST(1, 2k, 2l, TRUE) | 210 + 210 + 210 | 0 |
| Answer 9 B.6: GAMMA.DIST(y, a, 1, TRUE) for a = 2..20 on 129 doubles around y = a, at y = 30, 30.5, 31 and a = y = a +- 0.5 | 2,546 | 0 |
| Answer 11 Y1-c: YIELD on coupon dates, n = 2..20 periods, frequency 1, 2, 4, rates 0, 0.03125, 0.05, 0.0575, 0.125, price 100 +- 4 ulps | 2,280 | 0 |
| Answer 11 Q2: BINOM.DIST(k, n, p, TRUE) for n = 999999, 10^6, 2^20 - 1, 2^20, 2^20 + 1, p = 0.1..0.9, k near floor(np) and 0, 1, n-2, n-1; then BINOM.INV and CRITBINOM at that F and both neighbours | 225 + 425 + 425 | 0 |

E9's S_k arrays stop at k = 15 (31 cells): Touchstone's inline arrays take at most 32 rows. E10 (BETA.DIST
with bounds) waits for Touchstone's per-function deadline budget, which huge-shape BETA.DIST calls used up
(dc-hq2ec).
