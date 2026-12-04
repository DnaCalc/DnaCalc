# BETAINV's search loop at second shapes near DBL_MIN (dc-j9k.676, lane fbl2, 2026-12-04)

Excel 16.0.20625.20142 through Touchstone. What the loop does, read from 1,998 fresh rows
(`BETAINV(p, a, b)`, `b` = 1 to 4 times `DBL_MIN`, `p = b * r * 3^n`):

1. The scaled residual `factor * (cdf - p)` is stored; below `DBL_MIN` it is zero, and a zero scaled
   residual ends the search with the best iterate (strictly smallest residual; the start on ties).
2. Every trial of a correction counts against one budget of 700 for the whole search; the 700th is
   #NUM! unless the best residual is within 1e-12 of `p`.

With `b = DBL_MIN` the density at 0.5 is `b * 2^(2 - a)`, so a step from the start is admitted only
for `factor * p / b` in `[1, 2^(1 - a))`: the measured thresholds `t(a) = 0.5 + 2^(a - 2)` of the
earlier lanes. A step that lands in 0.7 < x < 0.946 meets the cdf's cliff (Excel's cdf there is 1e-33
where the root needs far less; the engine has the same values) and the way back costs 579 thirdings.

| rows | what | old kernel | new |
|---|---|---|---|
| 660 | `b = DBL_MIN`, 6 shapes, 11 `n`, 10 `r` (frozen 01747bf594038c8f) | 509 | 660 |
| 1,050 | `b` = 1.1, 1.2, 1.4, 2, 4 `DBL_MIN` (26e8e1abb8a86418) | 614 | 1,050 |
| 288 | `n` scans across the budget (0f40a07610c1480d) | 163 | 288 |
| 165 | fzd4 grid2 (dc-j9k.782) | 142 | 164 |
| 393 | fzd4 grid1, bit for bit | not exact (114 of 131 within 1e-9) | 369 |
| 90 | fzn3 grid | 74 | 90 |

The budget: the three grids leave 700 with the count before the flush test and 700 with it after
(their totals step by 2). 35 rows on which the two orders disagree (the flush falls on the 700th
trial; frozen 4bd6ef428365510b) all answer #NUM!: the trial is counted and the budget tested before
the scaled residual is looked at.

Files: `ask.py` (freeze predictions, ask, compare, write bank rows), `score.py` (re-score stored
answers), `tr.py` (iterate trace through temporary `FBL_TRACE` prints in `beta_newton_lower`; the
prints are not in the tree), `oldscore.py` (earlier lanes' readings). The probe binary is the
uncommitted `crates/calc-func/examples/fbl1_probe.rs` of docs/research/atanh-tail-2026-12-04.
Bank rows: dna-firehorse:~/codex-runs/fbl2/bank-rows/BETAINV-j9k676-{a,b,c}.json (709).

## The unit root below the normal range (dc-6wdee)

| rows | what | before | after |
|---|---|---|---|
| 168 | BETA.INV(p, 1, b, 0, upper), root 1e-290 .. below 1e-324, b 5 .. 4e307, upper 1, 2^100, 2^600 (frozen ae4c615f659bacfd) | 105 | 168 |
| 315 | F.INV(p, d1, d2), p = DBL_MIN .. 1e20 DBL_MIN | 275 | 314 |
| 315 | F.INV.RT, same grid | 305 | 315 |
| 315 | FINV, same grid | 304 | 314 |

- The root is the stored subnormal; the bounds scale it; only the published answer is flushed.
- Once the stored `9 * b` overflows (b from 0x7fbc71c71c71c71c = DBL_MAX / 9, bisected at p = 1e-100,
  1e-5, 0.3) the start 0.5 is the answer.
- F.INV, F.INV.RT and FINV read the unflushed root and pass a #NUM! of the beta quantile through.
- F.INV(0x002e5682fccaf2ff, 4, 10) 448 ulp and FINV(0x01be0f26dd96efeb, 3, 1e5) 241 ulp were one ulp
  in the A&S 26.5.20 start's `w` (dc-j9k.791): every operation is an x87 operation stored to
  binary64. 403 of 403 rows on which 64 store patterns disagree (frozen b43e27a6772b3df0; plain
  binary64 399, best extended pattern 179); F.INV, F.INV.RT and FINV then 315 of 315 each.
