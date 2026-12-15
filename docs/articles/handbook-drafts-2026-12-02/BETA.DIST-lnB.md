# BETA.DIST and its callers when the smaller shape crosses eight

A one-bit change in the logarithm of the beta function can move a cumulative probability by
many representable values. For example, take `x = 1/32`, the next binary64 number above eight
for `a`, and `4030983166f57560` for `b` (hexadecimal binary64). The following two computations
use the same logarithms, Stirling corrections and power series.

| How the last two corrections enter the sum | ln B | Cumulative probability |
|---|---|---|
| Subtract them first and add the stored difference | `c02eda01dc7c3604` | `3e98a28ed00a86ba` |
| Add one and subtract the other in separate steps | `c02eda01dc7c3603` | `3e98a28ed00a86ad` |

Excel 16.0.20625.20206 returned the first probability for both BETA.DIST and BETADIST.
The two candidate logarithms differ by one ulp. The probabilities differ by 13 ulps because
the series contains the factor `exp(a LN(x) − ln B)`. The logarithms in the table are reconstructions
from worksheet results and arithmetic. Excel supplied the probabilities.

## Reproduce the calculation

Let `m` and `M` be the smaller and larger shapes. With `M > 8`, the smaller shape still takes
the GAMMALN form at exactly eight. The first number above eight takes the two-shape Stirling
form. The distinction also affects BINOM.DIST, NEGBINOM.DIST, F.DIST and Student t tails
that use the same incomplete beta function.

Write `st` for rounding an operation to 64 significant bits and then storing it as binary64.
Use CalcFunc's `excel_log1p_times(c, u)` for the product of `c` and the logarithm of `1 + u`.
For the shapes above eight, `s(n)` is the shared Stirling correction. It evaluates ten
coefficients by Horner's rule in the stored square of the stored reciprocal of `n`, then
multiplies by that reciprocal. Store each multiplication and addition.

For `m > 8`, the finite calculation in `excel_ln_beta` runs in this order.

```text
S = st(m + M)
d = st(s(M) - s(S))
p = excel_log1p_times(m, st(M / m))
q = excel_log1p_times(M, st(m / M))
h = st(0.5 * LN(st(S / st(m * M))))
v = st(-p - q)
v = st(v + 0.9189385332046728)
v = st(v + h)
v = st(v + s(m))
lnB = st(v + d)
```

Computing `d` first lets the two small terms cancel at their own scale. Adding either of them
directly to `v` can discard bits at the scale of `v`. The smaller-shape form also uses `d`,
adding it to `GAMMALN(m)` before the other terms when `1 < m <= 8 < M`.

To test the grouping, keep `b < 40` and `st(b*x) <= 0.7` on the direct side of the mean so
that the power series runs. Screen for pairs where the two groupings predict different
probabilities. In run 34, 180 pairs at `x = 1/32` and `1/128` gave 360 such cases per name.
The stored difference matched all 360 for each name. The separate additions missed all 360.
This sample was selected to tell the formulas apart. A further 360 inputs per name around
eight also agreed with Excel.

## A second decision at small shapes

After handling the tiny-shape limit and reflecting to `x <= 0.5`, consider the case with both
shapes at most one and `a < min(0.2, b)`. The direct series runs when `st(a * LN(x)) < LN(0.9)`.
At equality the complementary series runs for `x >= 0.3`. Below 0.3 the calculation shifts the
second shape by 20 and completes the tail with `bgrat`.

Use the worksheet values of both logarithms to locate products just below the midpoint
between `LN(0.9)` and its next more negative neighbor. At 96 pairs the gap was at most
`2^-68`. Rounding the product to 64 significant bits reached the midpoint. The binary64
store then chose the even word `bfbaf8e8210a415c`, exactly `LN(0.9)`. A single binary64
rounding would give `bfbaf8e8210a415d` and take the direct series.

For five second shapes per pair, changing just that product to single rounding missed 423 of
480 central probabilities per name. It missed none of the 960 immediate neighbors. The same
decision changed 342 roots in a local screen of 3,480 inputs. Fresh BETAINV and BETA.INV
answers confirmed all 342 selected roots per name.

## Evidence and history

- Commit `b18156ad1` fixed the decision at eight (dc-7me49). Before that change
  `BINOM.DIST(7, 20, 0.95, TRUE)` and `BINOM.DIST(12, 20, 0.95, TRUE)` were 12 ulps off.
  Both matched afterwards. In the original 900-row BETA.DIST sample, differences fell
  from 24 to 19. That left the grouping above eight to resolve.
- Commit `595249365` landed the grouping and the small-shape comparison. See
  `cx5_ln_beta_above_8_and_small_shape_09_boundary_match_excel` in
  `crates/calc-func/src/ported/special_math_common.rs`.
- The worksheet tests in `crates/calc-func/tests/f1_stats.rs` cover the binomial examples,
  `beta_stirling_difference_above_eight` and `beta_rounds_the_log_product_before_selecting_the_series`.
  The latter two use dc-666py, ast1 run 34. The calculations and receipts are under
  `~/codex-runs/ast1/run34` on dna-firehorse. See `normal.log`, `beside.log`, `lnswitch.log`
  and `pivot.log`.
- Earlier investigations are in [Last-bit beta](../last-bit-beta.md) and
  [the recurrence sum](../../research/beta-bup-sum-2026-11-28.md).
