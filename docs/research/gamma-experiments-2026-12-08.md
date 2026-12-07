# Answer 9 gamma experiments: Excel against the engine (dc-6332.7)

Lane pt9a, 2026-12-08. Excel 16.0.20625.20174 (AMD Ryzen 7 4800H) through Touchstone; the engine at
bb7015377 through a calc-func example probe (calc_func::invoke, Fast mode, 1900 dates), the call the
witness judge makes. Inputs: the ready rows of `docs/architecture/review-2026-11/pro/harvest/9-harvest.md`
section 3, with windows cut from 1,024 to 64-256 consecutive doubles. Script `gamma-experiments-2026-12-08/gamma.py`;
every call and Excel's answer in `answers.json.gz` (the engine's answer is the same on every row).

20,365 calls, 0 differences:

| Experiment | Function | Calls | What it covers |
|---|---|---|---|
| B.1a | GAMMA.DIST, both forms | 1,536 | shapes in W(0.75), W(1.75), W(2.75), W(5.5) at x = ldexp(a, -80/-96/-112): the a < 1 normaliser and the shared mass |
| B.1b | GAMMA.DIST, both forms | 512 | W(1.1) at a = 2.75 and 5.5 (GAMMALN leaf) |
| B.2 | GAMMALN | 206 | 1 +- 2^-k and 2 +- 2^-k |
| B.3a, B.3b | GAMMALN | 1,023 + 768 | x = 2 + j 2^-51; W at 1.625, 2.5, 0.7, 1.5, 3, 8 (the B3 table) |
| B.4a | GAMMA | 4,864 | GAMMA(n + 1/4 + j 2^-49), n = -9..9 (stored seed through the recurrences) |
| B.4b | GAMMA | 1,024 | GAMMA(y) and GAMMA(1 + y) from 0.25 |
| B.4c | GAMMA | 1,280 | W at 1.5, -0.5, -1.5, -2.5, -3.5 (the harvest's added -2.5 and -3.5) |
| B.4d | GAMMA | 768 | W around 0x3c9cd2b297d889bc, 2^-53, 2^-52 |
| B.5a | GAMMA, GAMMALN | 768 + 768 | W at 1.25, 1.5, 1.75 |
| B.7a | CHIDIST, GAMMA.DIST TRUE | 1,280 + 1,280 | means 25/16, 9/4, 49/16, 25/4, 49/4: CHIDIST(2y, 3/5), GAMMA.DIST(y, 1.5/2.5) |
| B.7b | GAMMA.DIST TRUE | 704 | a = 2.3, 2.75, 5.3 at a + 1/4, a + 1, 30.5; a = 0.75 at W(1.1) |
| B.8c | POISSON.DIST, CHIDIST, EXP | 256 + 128 + 128 | W(60.01467269596327): k = 0 both forms, CHIDIST(2m, 2), EXP(-m) |
| C.3 | GAMMA | 3,072 | GAMMA(+-m), m = n + 1/4 + j 2^-45, n = 10, 16, 32, 64, 128, 170 |

So every hypothesis these experiments were to discriminate is now settled by the landed engine (G4 B3
table 74052f7a and the later seed, normaliser and Stirling work): no window shows a residual pattern.

Large-argument GAMMA (`gamma_large.py`): the three full-bank GAMMA failures are isolated. GAMMA at
95.10994273525388 (Excel `5e4cb7e926a18565`, engine `...69`), at -95.10994273525388 (`215bd4606164e00f`,
`...0b`) and at -42.31532344371169 (`b5539a4b007d0460`, `...61`) differ, while all 511 neighbours of
each (and of +42.31532344371169) and 4,096 uniform points in +-(20, 171) agree.

Not asked: B.3c (crossings to compute), B.5b, B.6 (trimmed by the harvest to the a == x edge), B.8a and
B.8b (need the R3 quantities), and the .13 rows B.5c, B.9, B.10, C.7 (B.9 and the inverses are settled by
dc-6332.18's Halley route: CHIINV 5919/5919, CHISQ.INV 3794/3794 on the full bank).

Later the same day: the three GAMMA points and GAMMA.DIST(1.517, 3) are Intel/AMD x87 class rows, not
engine faults. The probe built with `--features x87-amd` gives Excel's bits on all four (and on
GAMMA.DIST(1e-100, 0.733) and LN at its x); this host's x87 is Intel, Excel's host AMD (dc-ymjf.7;
dc-r3k4b closed).
