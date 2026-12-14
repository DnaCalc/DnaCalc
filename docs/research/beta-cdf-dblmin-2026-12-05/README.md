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

## The power series at first shapes below 1e-9 (dc-71ndz)

BETA.DIST(x, a, DBL_MIN, TRUE) for x <= 0.7 is `EXP(hi) * sum * (1 + dropped)` with
`sum = 1/a + sum(t_n / (a + n))`. `EXP(hi)` is the worksheet's EXP (70 of 70 arguments, subnormal
results included), so Excel's stored sum reads back from each answer: one candidate on 900 of 900
rows (x = 1/2 and 1/4, a = 3e-16 .. 1e-9).

- The sum stops after a term n >= 2 whose power `t_n` is at most `10 * 2^-52 / a`. It does not run
  on until the stored sum stops changing.
- In the engine's arithmetic the 900 rows fit a tolerance of 9.98 to 10.02 times 2^-52 (9.96 and
  10.04 lose one row each); 152 rows placed at `t_n a` = 9.99 .. 10.01 times 2^-52 fit `<= 10 * 2^-52`
  (152) and not 2.22e-15 (96).

| rows | what | before | after |
|---|---|---|---|
| 900 | x = 1/2, 1/4; a = 3e-16 .. 1e-9 (frozen 049959701550c9e5) | 599 | 900 |
| 152 | on the tolerance (c14bb780e84d7e4d) | 45 | 152 |
| 70 | the pinned BETA.INV iterates (dc-gqlnv) | 66 | 70 |
| 393 | fzd4 grid1, BETA.INV(DBL_MIN, a, DBL_MIN), bit for bit | 369 | 393 |
| 165 | fzd4 grid2 | 164 | 165 |

The original probes did not separate whether the tolerance is `10 * 2^-52 / a`, `10 * 2^-52 * sum` or `t a <= 10 * 2^-52`
(they agree on every row in those sets). Bank rows: ~/codex-runs/fbl2/bank-rows/BETA.DIST-71ndz-a.json (301).

### Separating the bounds (dc-skt2p, 2026-12-14)

Use the updated sum. After at least two terms, stop when `abs(t_n) < st(10 * 2^-52 * sum)`.
Here `st` stores the product as binary64. Keep the independent stop when adding a term leaves
the stored sum unchanged.

With x = 1/2 and b = 2^-56 the second power is exactly 1/4. At a = 0x3d0400000000001f the
first two additions lift the stored bound to 1/4. Equality takes another term. Decreasing a
one ulp raises the bound one ulp above 1/4 and stops the series. The initial reciprocal and
the sum after just one term both give bounds below 1/4 at these two inputs.

On 5,926 BETADIST calls around powers one through thirteen, this rule predicted every word.
Testing against the initial reciprocal as before missed 2,418, testing the prior sum strictly
missed 1,460, keeping the bound extended missed 273 and including equality missed 618.
Allowing a stop on the first power missed 121. These inputs include scaled bounds. Source
was Excel 16.0.20625.20206 through Touchstone on GOVERT-OMEN, AMD Ryzen 7 4800H.
See dna-firehorse `~/codex-runs/ast1/run10/proof.py` and `proof-full.log`.
