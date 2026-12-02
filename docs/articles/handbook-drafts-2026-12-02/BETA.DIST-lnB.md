# BETA.DIST and its callers: ln B when both shapes are 8 or more

**Statement.** The incomplete beta behind BETA.DIST, BINOM.DIST, NEGBINOM.DIST, F.DIST and the
Student t functions needs `ln B(a, b)`. Excel uses one form while the smaller shape is at most 8
and another (a pair of Stirling corrections) above it. The switch is at "smaller shape <= 8",
not "< 8". Above 8 the composition of the Stirling form is still not read: on about one row in
five the engine's `ln B` is one ulp from the value Excel must have used.

**Status.** The threshold: measured and landed. The form above 8: open, dc-7me49 (lane cx5 was on
it on 2026-12-02; its result was not on master when this draft was written, owner dc-c9jbu).

## Repros and counts (Excel 16.0.20625)

| What | Before | After b18156ad1 |
|---|---|---|
| `BINOM.DIST(7, 20, 0.95, TRUE)` and `BINOM.DIST(12, 20, 0.95, TRUE)` (shapes 13, 8 and 8, 13) | 12 ulp off | exact |
| 40 rows `BINOM.DIST(s, 20, p, TRUE)`, p = 0.95 and 0.05, s = 0..19 | | 40 of 40 |
| 900 fresh BETA.DIST rows, both shapes 8..300 | 24 differ | 19 differ |
| 1,800 fresh BINOM.DIST.RANGE rows | 485 differ | 482 differ |

What the open part looks like (tracker notes on dc-7me49, lanes fc8, fc10, fc38):

- Of the 19 BETA.DIST rows left, 13 are at x = 0.05 in the power-series arm (`b0 x <= 0.7`):
  a = b = 12 is -27 ulp, (205, 12) +59, (37, 12) -26.
- 90 fresh F.DIST.RT rows in that arm (b 8.5..17, a 20..131.5, x = 0.04): 71 exact. Giving each
  row its own correction of -1, 0 or +1 ulp on `ln B` reproduces Excel on 90 of 90, so the series,
  the exponential and the sum are right and only `ln B` is not. The 19 rows that need a correction
  have both signs and no pattern in a or b that anyone has read.
- Ruled out: raising the threshold to 12.5, 30 or no limit (52, 53, 53 of 900 differ: worse);
  the reference algorithm's own `betaln` above 8 (32 differ); all 5,040 orders of adding the seven
  terms, each at 53 and at 64 bits (best 72 of 90 against 71); double-double sums of five or
  seven parts (53 of 90).

Since no order of the same seven values works, one of the values differs: the two logarithms,
the normalising term or a Stirling correction. A one-ulp error in `ln B` grows to 11-58 ulp in the
answer because the series arm multiplies by `exp(a ln x - ln B)`.

## Source

Commit b18156ad1 (dc-7me49, lane fc8); test
`binomial_cdf_with_a_smaller_shape_of_exactly_eight_dc_7me49` in `crates/calc-func/tests/f1_stats.rs`.
Row files: `~/codex-runs/fc8/ex_b8b.txt`, `~/codex-runs/fc10/fd3.txt.ex` on dna-firehorse. Background:
[last-bit-beta.md](../last-bit-beta.md), docs/research/beta-bup-sum-2026-11-28.md.
