# The direct `bgrat` arm at the 80-bit level (lane fbl1, 2026-12-04)

Bead dc-7me49. Excel 16.0.20625.20142 through Touchstone (BETADIST; BETA.DIST's call budget was
spent by other lanes that hour). Nothing landed from this folder: the best candidate gains 7 bank
rows and loses 2. What is here is the measurement and the tools, for the lane that continues.

## The arm

`BETA.DIST(x, a, b, TRUE)` with `b <= 1`, `a >= 15`, `x > 0.7` is `st(u * summ)` with
`u = r * exp(g)` (TOMS 708 `bgrat`, seed `w = 0`). `T.DIST.2T` reaches it with `b = 1/2`.
Fresh random rows: 3,990 of 4,000 match (`exp5.py`, frozen SHA-256 `c9e8bef2c695929f`), all misses
1 ulp, both signs: the 10 BETA.DIST rows and the T.DIST.2T row the bank still fails are this arm.

## What was measured

1. **Excel's 80-bit product differs from ours in nearly every row** (`bg_ties.py`, `bg_ask.py`).
   A test-only nudge of the 80-bit product finds rows whose product is within `K` units (2^-64 of
   the significand) of a binary64 boundary and the signed distance `delta`. Of 2,788 such rows
   Excel is on the other side in 45% at `|delta| = 1`, 33% at 5, 20% at 10, 8% at 16-24, equally
   for both signs. The model is accurate, not Excel's program; only one row in 400 shows it.
2. **No stored intermediate explains it** (`bg_score.py single`): storing `exp(g)`, `u`, `j` or
   the running sum to binary64 drops the fit from 2,190 to about 1,300 of 2,788 (chance), so those
   are 80-bit in Excel too; every other single store changes under 20 rows.
3. **The flip rate does not depend on `b` and falls with `a` and with `x`**; flips for one shape
   are one-sided (52 of 67 shapes with two or more flips). The larger part is a factor that
   depends on the shape alone, that is `exp(g)`.
4. **Per-shape offset** (`bg_ties.py ... shapes 60`, `bg_shape.py`): 60 shapes, 60 near-boundary
   `x` each, 3,600 rows (frozen SHA-256 `770051ac8e693d8a`). A single offset per shape leaves 150
   of 346 flips unexplained; the offsets are erratic in `a`, a few units, up to 23-38 at
   `(16.5, 0.75)`. File `shape_eps_bgs1.json`: `[a, b, lo, hi, violations, rows, a_hex, b_hex]`,
   the interval in units of 2^-63 relative.
5. **Excel's `g` is nearer the true value than ours** (`gtrue.c` in float128, `bg_true.py`): with
   our error in each term of `g = -a rlog1(b/a) + (b - 1/2) ln(1 + b/a) - b ln(1 + (b-1)/(2a)) +
   (s(a+b) - s(a))` removed, the measured offset is matched within 1.5 units on 40 of 57 shapes
   (18 with our `g`). Removing only the `rlog1` term's error gives 28.
6. **All-extended terms** (hooks `FBL_XR=71 FBL_BGS=15`: `b/a` unrounded, `rlog1`, both logs and
   the Stirling series kept in the registers): 40 of 57 shapes within 1.5 units; near-boundary
   rows 2,190 -> 2,393 of 2,788 and 3,254 -> 3,372 of 3,600; random rows 3,990 -> 3,990 (4 gained,
   4 lost); 48-function bank +7, -2 (BETA.DIST `oc939` and `beta-end-initial-derivative $[20]`).
   Every sub-combination loses bank rows as well (5 tried). Relative to this candidate 21 of 57
   shapes still need a non-zero offset (2 to 16 units, mostly negative at `b = 0.2`) and 144 of
   3,558 rows are unexplained by any per-shape offset: there is an `x`-dependent part too.

7. **Coordinate search over the hook switches** (`bg_search.py`: which of `b/a`, `(b-1)/(2a)`,
   `rlog1`, the two logs, the Stirling series' four stages and the five partial sums of `g` are
   stored), scored on the 57 per-shape intervals from five starts: every local optimum has 22-23
   shapes inside its interval (all-extended 20, the model 9). Excel's `g` is not in this family
   of store choices over the model's formula.

## Ruled out

- The three `rlog1` forms (`e r - 2 tail`, `r (e - 2 sum)` stored or not): within 20 rows of each
  other.
- TOMS `algdiv`'s direct series for `s(a) - s(a+b)`, with exact or TOMS' 15-digit constants,
  stored or not: 2,227-2,230 of 2,788, the same as an extended Stirling series.
- A one-ulp error in a single binary64 input (`nu`, `z`, `r`, `s(a)`, `s(a+b)`, `rlog1`, the logs,
  `b/a`): none makes Excel's answer reachable on all rows (`bg_cover.py`; best 2,669 of 2,788).
- The basym `rlog1` series by the term recurrence: no bank row changes.

## To continue

Apply `probe-hooks.patch` to `x87_chains.rs` (it is the diff against `feab905da`; `FBL_XR` bit 64 keeps `b/a` unrounded, bit 128 `(b-1)/(2a)`), build
`fbl1_probe.rs.txt` as `crates/calc-func/examples/fbl1_probe.rs`, and score candidates with
`bg_score.py bgt1 ENV=...` (rows and Excel answers: `~/codex-runs/fbl1/w/res_bgt1.json`,
`res_bgs1.json` on dna-firehorse; 954 differing rows in `~/codex-runs/fbl1/bank-rows/BETADIST.json`).
The per-shape file is the sharper test: a candidate for `g` must land inside the 57 intervals.
Next questions: the 21 shapes with a residual offset (is Excel's Stirling difference a shorter
series?), then the `x`-dependent part with `g` fixed (is `r` unrounded in `u` and `j`?).

## Lane fbl2, 2026-12-05: parameter-free tests on the 57 per-shape intervals

Nothing landed. `fbl2_gc.c` (float128) gives the exact `g` and, for each candidate term, the
residual of a binary64 or 64-bit store in units of 2^-63; `fbl2_srch.c` searches store patterns
exhaustively. Intervals below are what Excel's `g` needs relative to the exact `g`.

- Exact `g`: 20 of 57 shapes inside their interval, 40 within 1.5 units (the engine: 9 and 18).
- Exact plus the rounding of one stored term (21 candidates, binary64 or 64-bit, from the engine's
  form and from TOMS 708's `algdiv` form: `w`, `d ln(1 + b/a)`, `b (ln a - 1)`, `b ln nu`, `ln a`,
  `ln nu`, both log-gammas, both Stirling values): at most 23 inside. Two binary64 stores: 22.
- Every one of the 8,192 patterns "store to binary64 or keep" over the engine's form (h, rlog1,
  the three products, both logs, both Stirling values, their difference, two partial sums), with
  correctly rounded function values: at most 27 inside, 43 within 1.5.
- TOMS 708's literal `algdiv(b, a) + b ln(nu)` with the stored `nu`: ruled out by size. `nu` is
  inexact for most shapes, which alone moves `g` by up to 170 units; Excel is within 11.
- What the needed offsets look like: |offset| up to 8-11 units at a = 16..21 and 1-5 at a = 40..60,
  erratic from shape to shape (b = 0.3: +5.9 at a = 28, at most +1.1 at a = 31, +3.4 at a = 32), so
  rounding, not a missing smooth term. Half an ulp of a binary64 value near 0.004..0.016 is 4-8
  units: the size of `b/a`, `ln(1 + b/a)`, `s(a)` at a = 20. A function value that is one ulp off
  the correctly rounded one (Excel's own `ln(1 + u)` or Stirling routine) fits that size and is
  the next thing to test: take the engine's own helper values in place of the exact ones in
  `fbl2_srch.c`.

| b | a | needed lo | needed hi | exact g |
|---|---|---|---|---|
| 0.1309 | 31.0000 | 0.44 | 4.31 | 5.737e-06 |
| 0.2000 | 20.0000 | -8.10 | -7.25 | 2.082e-05 |
| 0.2000 | 21.9549 | -6.09 | -4.74 | 1.721e-05 |
| 0.2000 | 22.7547 | -8.78 | -2.31 | 1.600e-05 |
| 0.2000 | 28.0000 | -5.23 | -0.60 | 1.050e-05 |
| 0.2000 | 31.0000 | -2.03 | -1.65 | 8.542e-06 |
| 0.2000 | 31.5000 | -3.22 | -2.71 | 8.270e-06 |
| 0.2000 | 35.5000 | 1.08 | 3.95 | 6.493e-06 |
| 0.2000 | 42.8946 | -4.97 | -1.45 | 4.430e-06 |
| 0.2000 | 43.0000 | -0.82 | -0.25 | 4.408e-06 |
| 0.2000 | 46.0000 | -1.58 | -1.16 | 3.847e-06 |
| 0.2000 | 49.3175 | -1.29 | 4.13 | 3.343e-06 |
| 0.2000 | 58.0000 | -3.25 | -2.66 | 2.411e-06 |
| 0.2000 | 58.5589 | -4.50 | 3.56 | 2.365e-06 |
| 0.2400 | 27.1213 | -2.92 | -1.22 | 1.318e-05 |
| 0.2400 | 28.2766 | -0.73 | -0.18 | 1.211e-05 |
| 0.2400 | 33.0000 | -7.54 | 0.05 | 8.855e-06 |
| 0.2400 | 41.7530 | -3.00 | 0.70 | 5.505e-06 |
| 0.2400 | 45.0000 | -1.65 | 1.26 | 4.733e-06 |
| 0.2400 | 54.0000 | 0.07 | 1.67 | 3.278e-06 |
| 0.2400 | 54.3921 | 1.01 | 1.95 | 3.230e-06 |
| 0.2914 | 42.0000 | -0.21 | 0.40 | 6.406e-06 |
| 0.3000 | 27.3364 | -1.80 | 4.41 | 1.562e-05 |
| 0.3000 | 27.6363 | -6.06 | 5.33 | 1.527e-05 |
| 0.3000 | 28.0000 | 4.95 | 6.77 | 1.488e-05 |
| 0.3000 | 31.0000 | -3.26 | 1.13 | 1.211e-05 |
| 0.3000 | 32.0000 | 2.25 | 4.59 | 1.135e-05 |
| 0.3000 | 42.0000 | 2.35 | 6.11 | 6.557e-06 |
| 0.3000 | 59.0000 | 3.35 | 4.34 | 3.307e-06 |
| 0.3687 | 36.0000 | -3.05 | 2.03 | 1.042e-05 |
| 0.4007 | 50.0872 | 4.34 | 5.46 | 5.654e-06 |
| 0.4675 | 35.0852 | -3.21 | 0.71 | 1.255e-05 |
| 0.5000 | 21.0000 | 10.65 | 10.89 | 3.628e-05 |
| 0.5000 | 32.3644 | -1.10 | 3.64 | 1.515e-05 |
| 0.5000 | 34.0000 | -5.65 | 0.83 | 1.372e-05 |
| 0.5000 | 38.0000 | -2.09 | -0.32 | 1.096e-05 |
| 0.5000 | 41.0000 | 0.45 | 2.06 | 9.409e-06 |
| 0.5000 | 42.8049 | -1.41 | 4.51 | 8.627e-06 |
| 0.5000 | 43.4939 | 0.03 | 3.12 | 8.355e-06 |
| 0.5000 | 47.0000 | 1.67 | 3.43 | 7.149e-06 |
| 0.5000 | 47.3457 | -1.11 | 1.15 | 7.044e-06 |
| 0.5000 | 58.0000 | 1.28 | 2.12 | 4.685e-06 |
| 0.6229 | 29.0000 | 0.55 | 4.04 | 1.913e-05 |
| 0.7500 | 16.5000 | -0.68 | 14.87 | 5.096e-05 |
| 0.7500 | 20.6717 | 0.76 | 1.00 | 3.237e-05 |
| 0.7500 | 24.5348 | -4.49 | -4.37 | 2.294e-05 |
| 0.7500 | 28.0000 | -4.53 | 0.16 | 1.759e-05 |
| 0.7500 | 30.1036 | -0.69 | 1.11 | 1.521e-05 |
| 0.7500 | 38.0000 | -1.83 | 1.94 | 9.530e-06 |
| 0.7500 | 42.5000 | 0.03 | 2.08 | 7.613e-06 |
| 0.7500 | 44.0000 | -3.92 | 4.85 | 7.102e-06 |
| 0.7500 | 46.0172 | -0.37 | -0.33 | 6.491e-06 |
| 0.7500 | 50.5000 | 2.38 | 3.06 | 5.387e-06 |
| 0.7972 | 30.0000 | 0.08 | 2.41 | 1.354e-05 |
| 0.8234 | 41.0000 | 0.07 | 0.67 | 6.601e-06 |
| 0.9114 | 16.0000 | -9.19 | -7.97 | 2.524e-05 |
| 0.9391 | 48.0000 | 1.76 | 2.21 | 2.009e-06 |
