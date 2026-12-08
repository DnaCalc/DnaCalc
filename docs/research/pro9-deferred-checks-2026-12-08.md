# Deferred pro-9 experiments asked as held-out checks (dc-6332.13)

Lane pt9a, 2026-12-08. Excel 16.0.20625.20174 through Touchstone against the engine at master
(calc_func::invoke probe). Scripts and Excel's answers in `pro9-deferred-checks-2026-12-08/` (the engine
gave the same answer on every row, so no bank rows).

| Experiment | Calls | Differences |
|---|---|---|
| Answer 10 E9: F.TEST(S_k, S_l), k != l = 1..15, S_k = 2k+1 values of mean 0 and sample variance exactly 1 (every call an exact tie); FDIST(1, 2k, 2l) and F.DIST(1, 2k, 2l, TRUE) | 210 + 210 + 210 | 0 |
| Answer 9 B.6: GAMMA.DIST(y, a, 1, TRUE) for a = 2..20 on 129 doubles around y = a, at y = 30, 30.5, 31 and a = y = a +- 0.5 | 2,546 | 0 |
| Answer 11 Y1-c: YIELD on coupon dates, n = 2..20 periods, frequency 1, 2, 4, rates 0, 0.03125, 0.05, 0.0575, 0.125, price 100 +- 4 ulps | 2,280 | 0 |
| Answer 11 Y5: YIELD with off-coupon settlement, 4 tuples, prices 90, 97, 100, 103, 110 times (1 + j 2^-40), j = -8..8, bases 0..4 | 1,700 | 1, the Intel/AMD x87 class (below) |
| Answer 11 Y6-c: YIELD with negative roots, 5 off-coupon and odd-n tuples, prices 101..10^4, bases 0..4 (110 negative answers, 10 errors) | 175 | 0 |
| Answer 11 I5-c: IRR d17 and d19 (from the prompt) at guesses 1..3 and 64 doubles around 2.0, cash scales 2^-20, 1, 2^20, guess omitted and 0.1; Excel's 3fa3670ea5237340 and 3f8f91595cbb3a00 at guess 2.0 reproduced | 462 | 0 |
| Answer 11 L2: PMT, PPMT, IPMT, CUMPRINC, CUMIPMT at rate 8.0499406029856276e-09 +- 16 ulps, nper 1, pv 0.05191834857052053, type 0 and 1 | 330 | 0 |
| Answer 9 B.5b: GAMMA on 256 doubles around exp(2^-j), j = 1..4 (where LN(t) reaches 2^-j) | 1,024 | 0 |
| Answer 11 Q2: BINOM.DIST(k, n, p, TRUE) for n = 999999, 10^6, 2^20 - 1, 2^20, 2^20 + 1, p = 0.1..0.9, k near floor(np) and 0, 1, n-2, n-1; then BINOM.INV and CRITBINOM at that F and both neighbours | 225 + 425 + 425 | 0 |

| Answer 10 E10: BETA.DIST with widths 2^-10, 1, 2^10, 3, 5 and bounds [-2, 6], [1, 3], [-1000, 1000], [0.1, 0.7], 5 shape pairs, 15 points, both forms | 1,350 | 0 |
| Answer 10 E5: BETA.DIST cumulative across the dispatch boundaries (a in W(15) at 15/16, b in W(40) at 1/32, a = b in W(100) at 511/1024, x in W(0.0875) at (5, 8), the mean and mode windows of (2, 5), (5, 2), (3, 7), (120, 140) at W(0.03)) | 1,024 | 0 |
| Answer 10 E6: BETA.DIST cumulative bgrat grid, a in {15, 16, 32, 50, 96, 118, 200, 320}, b in {1/16, 1/4, 1/2, 3/4, 15/16}, x in {3/4 .. 127/128} with 4 doubles each side | 2,160 | 1 (BETA.DIST(0.7499999999999999, 50, 0.5, TRUE), 1 ulp, not CPU class; dc-ua443) |
| Answer 10 E4: BETA.DIST both forms at 8 doubles around 2^-e, e = 40..80 step 4, 9 shape pairs | 1,584 | 0 |

E9's S_k arrays stop at k = 15 (31 cells): Touchstone's inline arrays take at most 32 rows. Also asked for
dc-hq2ec: BETA.DIST(0.1, a, 1, TRUE) and BETA.DIST(0.9, 1, a, TRUE) at 13 consecutive a around
DBL_MAX / ln 10 (`unit_edge.py`): Excel moves from 0 and 1 to #NUM! at a = 0x7fdbcb7b1526e50f (x = 0.1) and
0x7fdbcb7b1526e50e (x = 0.9), where the stored a LN(x) overflows; the engine after 3c4ed94bc gives all 26.

The Y5 difference, YIELD(44138, 47514, 0.0325, 96.99999999991178, 100, 4, 1), is one of a band: on 129
consecutive prices around it this Intel host's hardware x87 differs from Excel on 47 by 2-3 ulps, and the
calc-func build with `--features x87-amd` matches Excel on all 129 (dc-ymjf.7).
