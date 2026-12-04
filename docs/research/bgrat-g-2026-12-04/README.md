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
