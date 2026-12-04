# BETA.DIST cdf at second shapes next to DBL_MIN, x above 0.9465 (dc-65vvn, lane fbl2, 2026-12-05)

Excel 16.0.20625.20142 through Touchstone. With `b` tiny and x > 0.7 the cdf is the 20-term
recurrence (`bup`) plus the asymptotic arm (`bgrat` at first shape a + 20).

- x in (0.7, 0.9465): the arm's incomplete gamma is the continued fraction, whose answer for a shape
  of 1e-308 is about 3e-31 (absolute, the same for every b): the "cliff". Engine and Excel agree.
- x > 0.9465 (`z = -nu ln x < 1.1`): for b up to about 1e4 DBL_MIN Excel answers the recurrence sum
  alone. As x -> 1 that is b times the sum of 1/(a + i), i < 20 (4.95935 b at a = 1/2, 13.3994 b at
  a = 0.1); the true value grows like -ln(1 - x). From about 1.3e4 DBL_MIN the arm contributes and
  the answer is accurate.
- The edge in b, bisected to adjacent doubles at five (x, a):

| x | a | first b with the arm | b / DBL_MIN |
|---|---|---|---|
| 0.98 | 0.5 | 0x00e40329c3e12de3 | 10,246.3 |
| 0.9505 | 0.5 | 0x00e9b22a3fed664b | 13,156.3 |
| 0.999 | 0.5 | 0x00e2c30c23162f69 | 9,606.09 |
| 0.98 | 0.1 | 0x00e32d06fb50380b | 9,818.05 |
| 0.98 | 0.9 | 0x00e4de8bc1ac7bcc | 10,685.1 |

  `b_c exp(-z) (1 + z) v / 6 = DBL_MIN` with `v = 1 / (4 nu^2)`: the prefactor `u` times the arm's
  corrections `sum(d_k j_k)` started from j = 0. The engine's `u * s_no` is DBL_MIN at these edges
  to 1e-13 (it is 39, 188, 288, 78 units of 2^-1074 above and 39 below at the five pairs).
- Rule landed: when `|u * s_no| < DBL_MIN` (or `u` is zero) and the total is below 2^-970, the
  answer is the seed `w` for a second shape other than 1 (0 for the unit shape, as before).

| rows | what | before | after |
|---|---|---|---|
| 928 | b = 1, 2, 3, 4, 10, 1e3, 1e6, 1e12 DBL_MIN; a = 0.5, 0.1, 1e-6, 0.9; 29 x (frozen 4076714b271370ac) | 387 | 925 |
| 1,272 | b = DBL_MIN, cdf and pdf, x = 0.5 .. 1 - 2^-53, six a (a466eea039996cd8) | 1,224 | 1,272 |
| 15 | fzd4's bank rows (x = 0.9165 .. 0.993) | 12 | 15 |

Left: the five edge pairs differ on one side each (our product is off Excel's by 1e-14, relative),
and three rows at b = 1e6, 1e12 DBL_MIN are 1 ulp (the ordinary bgrat arm, dc-7me49).
Bank rows: dna-firehorse:~/codex-runs/fbl2/bank-rows/BETA.DIST-{65vvn-a,65vvn-edge,cdfgrid-dblmin}.json.
