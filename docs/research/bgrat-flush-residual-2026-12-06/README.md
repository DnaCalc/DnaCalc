# The `bgrat` arm on 2026-12-06: the shape offset, and what the flush-edge residual is not (lane fbl5)

Beads dc-7me49 and dc-ua443. Excel 16.0.20625.20142 through Touchstone; engine on dna-koderbot
(Intel Haswell, hardware x87). Scripts in this folder; row files in `dna-koderbot:~/codex-runs/fbl5/w`.

## Landed: `bm1` is one statement (10e69a363)

`bm1 = (b - 0.5) - 0.5` was a plain `f64` expression. For `b < 1/4` the first difference does not
fit binary64, so it rounded twice; Excel keeps it in the register and stores once. `bm1` then
differs by an ulp when `b - 1` is just off a midpoint, `nu = a + bm1 / 2` follows when that sum is
a tie, and the answer moves by up to 39 ulp.

How it was found: 3,000 random rows in the corner `b` 0.005 .. 0.15 (`a2.json`) had 6 misses of 8
to 16 ulp beside the 1-ulp ties. Public leaves at the same arguments (gamma density, GAMMALN, LN)
matched 3,000 of 3,000. `a5.py`, `a7.py`: every large miss sits at a tie of `a + bm1 / 2` with the
exact `b - 1` more than half an ulp from the engine's `bm1`. `b2.py`, `b3.py`: of 200,000 random
rows the two forms differ on 80, frozen (SHA-256 2c08394d472026dd): 80 to 0.

## The flush edge at large `a`: a residual of about one unit, constant along `b`

`d1.py`, `d4.py`: bisect the engine's flush edge in `b` for random (x, a) with `z` in 686 .. 703,
ask Excel 25 or 41 consecutive `b` around it. `d2.py`: from the engine's unstored correction (debug
hook, `dbg-hook.patch.txt`) and Excel's zero/non-zero pattern, the interval of constant offsets
(units of 2^-1074, relative 2^-52) that would reproduce the pattern.

| Set | Runs | Consistent with zero offset | No constant offset fits |
|---|---:|---:|---:|
| `d4.json`, random (x, a) | 873 | 683 | 5 |
| `d9-gen.json`, BETADIST | 229 | 177 | 0 |
| `d9-pow2.json`, `nu` an exact power of two | 86 | 67 | 2 |
| `d11-A.json`, 80 groups sharing x | 530 | 415 | |
| `d11-B.json`, 80 groups sharing `nu` and `a` | 525 | 433 | |
| `d14-C.json`, 25 groups sharing the stored `z` | 326 | 261 | |

What that says:

1. The needed offset never exceeds 1.29 units (histogram in quarter units from 0: 38, 72, 47, 15,
   10, 2). The stored logarithms of the model are right: unstoring `(b + 1) LN(-ln x)` loses 77 to
   120 of 21,825 rows, an exact `ln nu` loses 836 (`d5.py`).
2. The offset is constant over the 25 adjacent `b` of a run (868 of 873 runs have a non-empty
   interval). `d8.py` simulates noise on the engine's margins: independent noise per row of
   +-0.25 units already empties 24 intervals, a per-run constant with sd 0.5 to 0.6 units
   reproduces the observed counts (uniform +-1: 211 outside against 190 observed).
3. It is not `nu` arithmetic: with `nu` an exact power of two (`1/nu`, `nu^2`, `nu * ln x` all
   exact) 78% of runs are consistent, the same as generic runs (77%, 78%).
4. It is not a function of x alone or of `nu` and `a` alone: groups sharing one of them have a
   common offset 47 and 41 times in 80, shuffled groups 42 on average (`d12.py`).
5. No single binary64 store explains it. Sixty candidates (`d5.py`, `d6.py`, `d13.py`, `d16.py`:
   stores of the numerator, denominator, quotient, `exp(-z)`, the prefactor, the sum and its scaled
   forms, `1/nu`, `nu^2`, `v`, `z + b + 1`, `j_1`, `1/z`, `1/exp(z)`, `exp(-z/2)^2`, argument
   reductions of the exponential, extra stored logs of `z` and `-ln x`) score at most one run above
   zero offset. `d15.py` plants three such stores in the engine's own margins: one true store then
   scores 16 to 30 runs above zero and a wrong sign 59 below, so the test would have seen one.
6. It is not the stop of the correction sum: the last included term is 0.03 units (median), and
   dropping it or adding the next changes 683 to 673 and 684 (`d7.py`).
7. Running-exponent forms of the prefactor (the density's style, 24 orders of the four stored
   terms, `d3.py`) tie with the present form.
8. `Q(b, z)` is a stored double in the final sum: adding the stored correction to the unstored
   product drops 7,000 random rows from 6,985 to 5,310 matches.

The 1-ulp misses of the ordinary arm (15 of 7,000 random rows here) are the same residual seen
through `st(q + st(corr))`: a correction one ulp off decides the sum when it is a tie.

## The same-z design (asked later the same day)

`d14g.py` builds groups of runs that share exactly the same stored `z` with different x and `nu`
(guarded batches of 250 rows): 326 runs in 25 groups of 13 on average. If the residual were a
function of `z` alone (the exponential's own error) every group would have one common offset: 10
of 25 do (shuffled groups: 6.7 on average, at most 12). `d17.py` compares pairs: two runs that
share x agree on an offset 94.4% of the time against 93.9% for unrelated runs; sharing `nu` and
`a` 93.9% against 93.7%; sharing the stored `z` 91.8% against 93.6%. So the residual is not a
function of `z` alone either, nor a sum of one-variable parts: sharing any one of x, `nu`, `z`
leaves it as scattered as before.

## Where that leaves it

Constant along 25 adjacent `b`; not `nu` arithmetic; not a function of x, of `nu` (with `a`), or
of the stored `z` alone; no single store; not the stop rule. What has not been tried: a design
that fixes `b` exactly across runs (place each run's edge within 80 doubles of one `b` by
bisecting `a`, then ask the same 200 consecutive `b` for every run), which separates "depends on
the high bits of `b`" from "depends jointly on x and `nu`"; and the correction formed in a
different normalisation (`r exp(-u)` with TOMS 708's `u = algdiv(b, a) + b ln(nu)`), scored on
the 873 runs with the per-run intervals rather than by row counts.

## Service notes

The answer service refused BETADIST and BETA.DIST for an hour each (`excel-deadline-budget`)
after this lane's batches. A broad BETA.DIST sample with shapes log-uniform in 1e-3 .. 3e3 and x
within 1e-8 of 0 and 1 holds calls that run past the service deadline; six of them close the
function for every lane. Ask 50 rows of a new region first and keep batches small.

BETADIST answers these rows about a hundred times faster than BETA.DIST with a literal TRUE
(13,250 rows in a second against 21,825 in 330 s): use the legacy name for bulk rows of this arm.
