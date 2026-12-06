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

## Not done

`d14.py` (design C) builds groups of runs that share exactly the same stored `z` with different x
and `nu`: if the residual is a function of `z` alone (the exponential's own error) every group has
one common offset. It could not be asked: the answer service refused BETADIST and BETA.DIST for an
hour (`excel-deadline-budget`). A broad BETA.DIST sample with shapes log-uniform in 1e-3 .. 3e3 and
x within 1e-8 of 0 and 1 holds calls that run past the service deadline; six of them close the
function for every lane. Ask 50 rows of a new region first.

BETADIST answers these rows about a hundred times faster than BETA.DIST with a literal TRUE
(13,250 rows in a second against 21,825 in 330 s): use the legacy name for bulk rows of this arm.
