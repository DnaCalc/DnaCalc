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
| `f2.json`, `f4.json`, `f5.json`, flat-top runs of 401 rows | 25 | 0 | 25 |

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

## Flat-top runs: the residual is not constant along `b` (asked last, corrects point 2 above)

The correction has a maximum in `b` near 0.864. `f4.py` tunes (x, a) by whole doubles until that
maximum sits within three units of DBL_MIN; over 401 consecutive `b` at the top the smooth part
is flat to 1e-3 units, so every row compares the model's own stored-log sawtooth (spread -15 to
+9 units) plus an offset with zero. 25 such runs (10,025 rows, BETADIST):

- No run is consistent with one constant offset. The bound from the non-zero rows exceeds the
  bound from the zero rows by 0.24 to 1.42 units (mean 0.93; `f7.py`).
- The engine is on the wrong side with a margin above 0.15 units on 137 rows: 95 where Excel is
  zero and 42 where it is not.
- No single change makes more than one run consistent (`f7.py`: four forms of `d_1`, the numerator
  store, the stored power, five added stores, exact `ln nu`, exact `ln B`), and no pair of them
  (`f8.py`). Added stores make the crossing worse by about 0.1 units each, as noise would.
- The same runs confirm the model's stored exponent pieces sharply (`f9.py`): an unstored
  `b + 1`, a 64-bit `LN(-ln x)`, both, or `b L + L` move the mean crossing from 0.93 to 2.0 ..
  4.5 units, and six other formations of `d_1` (`f10.py`: a 64-bit 1/6 on either side, `b / 6`,
  one store of the difference) move it to 4.4 .. 6.0 units. `d_1 = st(st(b * RN(1/6)) - RN(1/6))`
  stands.

So near `b` = 0.864 Excel's correction differs from the model's row by row, by up to about 0.7
units either way. The 25-row runs of the first part could not see it: they hold two or three
rows near zero margin, and most of them sit at small `b`, where `d_1 = (b - 1) / 6` has no
cancellation. "Constant along `b`" was a statement about what those runs could resolve.

## Where that leaves it

Not `nu` arithmetic; not a function of x, of `nu` (with `a`), or of the stored `z` alone; no
single store; not the stop rule; and at `b` near 0.864 not constant along `b`. The flat-top runs
are the instrument for the next step: a candidate program is right when it makes all 25 runs
consistent (`f7.py` prints the count). Already excluded on them: other formations of `d_1`
(`f10.py`), `ln B(a, b)` taken before its last store (`f11.py`: the bounds cross by 3.3 units),
an unstored power or a 64-bit logarithm in the stored exponent (`f9.py`). Every per-row rounding
of the model that was varied is confirmed, and every single added store makes the crossing
slightly worse, so what Excel has in addition is not one more store of the present formula's
intermediates. TOMS 708's own normalisation, `U = r exp(-u)` with `u = algdiv(b, a) + b ln(nu)`
and `r = exp(b ln z - z - GAMMALN(b))`, scored as a full second model (`f12.py`, 48 store
patterns): the bounds cross by 7.5 to 10.8 units on eight runs against 0.93 for the present
model, so it is excluded. Next: whether the quantity Excel tests is the value it adds to `q` or
a separately formed product, and stores inside the pieces of `ln B(a, b)` and of the first
recurrence step that the debug hook does not print yet.

## 2026-12-11, lane fxd1: no rounding of the present formula explains it, and nu's last bit does not matter

Offline (the Excel service was down), engine at 9c268f02a, the same 25 flat-top runs (10,025
BETADIST rows in `f2.json`, `f4.json`, `f5.json`). Scripts in `fxd1-2026-12-11/`; the debug hook
(`dbg-hook.patch.txt`) prints every intermediate of the correction, the pieces of `ln B(a, b)`,
`q`, `r` and `d_1 .. d_3`.

Instrument (`lp.py`): a linear program finds the largest margin `t` by which per-run offsets plus
free weights on candidate features separate Excel's zero and non-zero rows (the 7,035 rows within
8 units of the edge). Offsets alone give `t = -0.71`; a true set of features gives `t > 0`.

1. Free weights (|w| <= 4) on 114 features at once reach only `t = -0.23` (`pp.py`): binary64
   stores of every partial product of `exp(-z)`, the numerator, `1 / den`, `s_no`, `nu`, `nu`,
   `1 / z`, the partial sums and stored leaves of `ln B`, the unstored numerator, log power and
   `b + 1`, exact `ln B`, and the own errors of `q` and `r`. Variants: the first term `d_1 j_1`
   in place of `s_no` -0.34 (`pp2.py`); the sum seeded with `J_0 = q / r` as in TOMS 708 -0.31
   (`pp3.py`); round-toward-zero stores of every partial product -0.24 (`rz.py`); stored ratios
   `corr / q`, `corr / r`, `q / r` -0.55 (`rho.py`). The residual is no weighted mix of the
   roundings of the present formula's intermediates.
2. Whole programs (`sim.py`): 7,200 orders of the product chain in plain binary64 (every step
   rounded; `s_no` and `den` each in two forms) give at best a mean gap of -0.77 and at most one
   consistent run (the model: -0.93, none). All 5,040 orders of summing the six pieces of `ln B`
   with LN(nu) (`lbperm.py`): the model's order is best, tied only by the orders that swap the three
   small leading pieces (with or without LN(nu) in the chain); every other order is worse (-1.40 and
   down). The `ln B` formula and its order stand.
3. Two natural experiments in the rows. (a) Runs f5:11 and f5:12 differ by one ulp of `a`: `nu`
   differs by one ulp; `z`, `x`, the numerator and `d_1` are identical, `ln B` on 398 of 401 rows.
   Excel's zero pattern is identical on 400 of 401 rows (the other is a row where the stored
   `ln B` differs) and the model misses the same rows in both. The residual does not depend on the
   last bit of `nu` or `a`: a rounding of anything that carries `nu` other than through LN(nu)
   (`s_no`, `v`, `j_1`, `nu^2` alone) is excluded. (b) 23 of the 25 runs share one of five `b`
   grids (3 to 8 runs per grid at different x, a, z). A free offset per `b` (|d| <= 2) plus the
   per-run offsets cannot fit the grids of 4, 5 and 8 runs (`t` = -0.02, -0.07, -0.11;
   `bonly.py`): the residual is not a function of `b` alone.

4. One x87 exponential for merged factors, computed in the hook with the engine's own operations
   (`var.py`, hook lines `BGV`): `exp(lp - z) / den`, `exp(lp - z - (ln nu + ln B))` in two orders,
   `exp(-z - (ln nu + ln B))` times the stored numerator, `exp(lp - (ln nu + ln B)) exp(-z)`: mean
   gaps -0.94 to -1.06, none consistent. Also the 263 tail ties of the recorded BETADIST and
   BETA.DIST rows (`ties.py`): the sign of the unstored correction's dropped bits gives Excel's side
   on 188 (71%), as the noise model expects, not as a rule.

So the residual is a function of `b` together with x or `z`, not of `nu`, and it is not a rounding
of any intermediate the model forms. A candidate program must keep (a) and reach `t > 0` in
`lp.py` (or 25 of 25 in `f7.py`).

Later the same day (lane fxd1, run 4, offline again), two more negatives on the same runs:

5. (a) does not exclude a store whose value is equal in both runs: `st(1 / nu)` agrees when `nu`
   moves by one ulp, so TOMS 708's literal first step in binary64 was scored as a whole program
   (`tl.py`): `v = 0.25 * (1 / nu)**2` in three store patterns, `z + bp2n + 1` as `(z + b) + 1`,
   `z + (b + 1)` or exact, `j` and `dj = d_1 j` stored or not. All 48 forms leave 0 of 25 runs
   consistent with mean gaps -0.97 to -1.22, against -0.93 for the model.
6. A smooth difference along `b` (`trend.py`: a per-run offset plus a polynomial in the run's `b`
   index) does not fit either: degree 1 makes no run consistent, degree 2 or 3 two of 25. The
   residual is row-by-row, not a misplaced maximum or a slope.

2026-12-12 (lane fxd1, run 5, offline): along a flat-top run `b` moves by one ulp per row, so a
row-by-row residual must come from a rounding that changes with each ulp of `b`. The 114 features
of point 1 held none of the TOMS 708 prefactor's own terms, so `tomsf.py` adds 18 of them beside 8
of the model's (26 in all): `b RN(ln nu)` and `b RN(ln z)` with and without a store, `st(b L)`,
the error of a stored `ln Gamma(b)`, stores of `Gamma(b)`, `1 / Gamma(b)`, `z^b`, `nu^b`, `(-ln x)^b`,
`exp(st(b ln z))`, `exp(st(b L))`, `b (1 + st(gam1(b)))`, `st(ln Gamma(a + b))`, `st(b ln a)` and
`st(b ln(a + b))`. All 26 at once reach `t = -0.53` against `-0.71` for the offsets alone, with
the weights pinned at +-4 on near-duplicate pairs (noise fitting); the best single feature
reaches `-0.67`. None of them is the missing rounding.

## Service notes

The answer service refused BETADIST and BETA.DIST for an hour each (`excel-deadline-budget`)
after this lane's batches. A broad BETA.DIST sample with shapes log-uniform in 1e-3 .. 3e3 and x
within 1e-8 of 0 and 1 holds calls that run past the service deadline; six of them close the
function for every lane. Ask 50 rows of a new region first and keep batches small.

BETADIST answers these rows about a hundred times faster than BETA.DIST with a literal TRUE
(13,250 rows in a second against 21,825 in 330 s): use the legacy name for bulk rows of this arm.

## 2026-12-12, lane fxd1 run 6: a finite-regime instrument, and the normalization is the compensated exponential

Excel 16.0.20625 through Touchstone; engine 8a76ff51f on dna-koderbot. Scripts in
`fxd1-2026-12-12/` (paths in them point at `dna-koderbot:~/codex-runs/fxd1/w7`).

**Instrument.** In the finite regime the answer is `st(q + st(corr))` and `q` is right, so a row
whose `q + st(corr)` lies within a few units of the correction from a rounding midpoint of the
tail says which stored correction Excel had (`kint.py`), and with the engine's unrounded
correction an interval for Excel's unrounded one (`icens.py`). `gen.py` draws random direct-arm
rows (x 0.715 .. 0.985, a 16 .. 4000 log-uniform, b 0.02 .. 0.98) through a debug copy of the
engine and keeps those within 3.5 units of a midpoint: 11,861 of 2,000,000 (seeds 1 .. 5),
asked through BETADIST in seconds (`ask.py`). Each candidate program is scored by how many rows it
reproduces exactly, with no free offsets (`hyp.py`, `x87.py`: every operation rounded to 64 bits,
stores to binary64, x87 double rounding). Unlike the flat-top runs, the rows spread over the
whole arm, so leaf roundings and run-level parts are seen too.

**Result (landed in 98d366159).** The engine's prefactor `exp(-z) / exp(LN(nu) + ln B)` in the
register reproduces 10,838; Excel's compensated exponential `excel_exp_compensated(-z, [LN(nu),
ln B])` (stored differences, EXP of the last, times the stored EXP of each dropped part, each
product stored), times the stored power, 11,142 (`h5.py`, `h8.py`; Python model 11,117, the
engine's exact x87 11,142). The other subtraction order 10,954 .. 11,011; the power inside the
chain at best 10,659 (`h12.py`); products left in the register 10,912; `1 + dropped` factors that
round to even are the same as x87 EXP's double rounding. Flat-top runs: mean gap -0.925 ->
-0.614, answers 9,810 -> 9,861 of 10,025 (`flatnew.py`). Recorded fnb rows: BETADIST 262 -> 134,
BETA.DIST 198 -> 105. Banks in the commit.

**What is left.** The interval-censored residual of Excel's correction against the new form is
relative (its size scales with the correction's mantissa), bell-shaped (a Gaussian fits better
than one, two or three uniform roundings, `dist.py`) with sd 0.41 units of 2^-52 at mantissa 1
(0.78 before), mean 0, and the same over z, a, b, x, |ln B|, LN(nu) bins (`h16.py`); x > 0.9
and |lp| >= 4 are a little larger (0.89, 1.3). Checked and equal to Excel: the stored power is
Excel's POWER(-ln x, b + 1) on 11,860 of 11,861 rows (`powq.py`); EXP of the stored difference
and of both dropped parts on all 32,730 arguments (`expq.py`); BETA.DIST(..., TRUE) equals
BETADIST on all rows (`askbd.py`). Excluded on the instrument (each scored as a whole program):
every single binary64 store of a partial product of T, the power, s_no, nu, nu, 1/z (`h11.py`,
`h22.py`: no feature weight near 1); an all-binary64 tail in 300 orders (best 10,895); the
factor order and pairing inside the compensated exponential (`h19.py`); every s_no variant (all
binary64, stored j, dj, sum, v, z + b + 1, 4 nu^2, unstored d or c, other stops; `h14.py`,
`h20.py`) and d_1 forms (`h26.py`); POWER in base 2, an extended LN(-ln x), a compensated power
(`h13.py`); TOMS 708's u = r exp(g) (8,867); unstored, round-toward-zero or singly rounded final
stores. T.DIST.RT and T.DIST.2T on 20,000 random rows each are unchanged by 98d366159 (+2/-2,
0/0).

Later the same run, more of the same instrument:

- Excel's public LN(nu), LN(-ln x), LN(x), LN(a + b) and GAMMALN(b) equal the bgrat leaves on
  11,860 .. 11,861 of 11,861 rows (`lnq.py`), so every leaf of the exponent is Excel's own.
- Every store pattern of the compensated chain and the power (2^6 = 64 combinations, `h33.py`):
  all stored is best.
- One weak signal (`h30.py`, `h31.py`): the residual correlates with the rounding of b + 1 scaled
  by 1 / (z + b + 1) (dLL 58, sd from 0.577 to 0.551). Storing b + n2 + 1 in the series
  (`evalv.py`, debug-tree switch `FXD1_V=b`) gains 22 and loses 9 of the 11,861 rows, the
  recorded rows +1 / -1 and the flat-top runs nothing: not landed.
- The five 1-ulp BETADIST / BETA.DIST rows lane fzb1 posted on dc-ua443 (b 1.5, 1.75, results
  near 2^-1015) never reach bgrat: they take `bup_160` with `x0 <= 0.7`, `w < 2^-970` and a
  flushed `bpser`, i.e. dc-j9k.86's rescaled sum (`excel_beta_bup160_rescaled`, 78 of 80 at
  landing). They belong to that path, not to this residual.

## 2026-12-12, lane fxd1 run 8: the powered sum is stored, and what is left sits in the series sum

Offline (Excel service down from 16:25 UTC), on the run-6 tie instrument (11,861 rows) and fbl5's
flat-top runs; engine 40c337196. Scripts in `fxd1-2026-12-12-run8/` (paths point at
`dna-koderbot:~/codex-runs/fxd1/w12` and `w7`).

**A faster instrument.** `ld.py` ports the instrument to numpy's 80-bit long double (x87
extended, so a store is `astype(float64)`); it reproduces the Python model (11,117) and the
engine's 11,142 exactly and scores a program in milliseconds. `series.py` is the bgrat `j_0 = 0`
series in the same arithmetic; with `eps = 2^-52` it equals the engine's `s_no` on all rows.

**Theory, not a fit: a store fingerprint.** A binary64 store of a value `V` adds a relative
error uniform within `+-0.5/m_V` units (`m_V` its mantissa), so the residual's variance falls
as `1/m_V^2` along that store's mantissa, whatever its rounding direction. `fp.py` fits that
law for 70 candidate values: the strongest is `(-ln x)^(b+1) * s_no * nu^2 / z` (sd 0.47 at
`m` 1.08 down to 0.33 at 1.92). As a program (`pw2.py`): `T1 * st(power * scaled sum)` 11,227
of 11,861 (+243 / -133 against the model), with `T1` the compensated normalization. `trees.py`
scores every product tree of `{T1, power, s_no, nu, nu, 1/z}` with every store pattern (17,280
programs): the best are this one store in any order of its five factors (11,228 .. 11,229);
no second store helps. Under it, the series' stored `b + 2n + 1` (the weak run-6 signal) adds 15
(`ser3.py`): 11,242.

**Confirmed again under the new chain** (each worse): `d_1` from an extended or stored 1/6 or
`(b - 1)` (`ser4.py`, `ser7.py`: the model's `st(st(b c) - c)` is best by 110); stored `v`,
`j`, `z + b + 1`, `rhs`, `dj`, the sum (`ser3.py`); `nu` or `z` unstored in the series or the
scaling (`ser9.py`, `ser10.py`); `-ln x` in place of `nu / z` (`ser5.py`); an extended power
(`ser6.py`); the normalization's 64 store patterns and placements of the stored product
(`t1x.py`: all stored is best); a single-rounded tail (`tail1.py`); stop rules (`ser8.py`);
`ln B` fed to the compensated exponential as its pieces or exact (`lb1.py`: 9,741 .. 10,802,
so the stored `ln B` is Excel's); the power exponent split as `b ln T + ln T` (`pw1.py`).

**Landed.** The engine stores the powered sum and `b + 2n + 1`. Recorded fnb rows: BETADIST
134 -> 107 differing (+39 / -12), BETA.DIST 105 -> 85 (+31 / -11), T.DIST.2T 1 -> 0. Full
banks (hard x87, this host): BETA.DIST 30,744 -> 30,769 (+55 / -30), BETADIST 17,168 -> 17,194
(+68 / -42); the 26 other incomplete-beta callers unchanged. Flat-top runs 9,861 -> 9,920 of
10,025. Every lost row is a 1-ulp tail tie or a `DBL_MIN` flush edge of this arm, the two
classes the remaining residual decides.

**What is left, located.** With the product stored, Excel's stored product can be read row by
row: each row says whether it is `st(P)` or one ulp away (`flip.py`). The misses are 1-ulp
flips of `st(P)`, concentrated where `P` lies near its rounding midpoint (`flip2.py`): Excel's
`P` differs from ours before the store, by about 0.35 units of 2^-52 (interval-censored sd,
`flipreg.py`), flat over a, b, x, z, the higher terms' share (1e-4 .. 4e-3 of the sum, so not
the higher terms) and the mantissas. Its leaves (`power`, `nu`, `z`, `d_1`, stored `b + 1`) are
confirmed, so the difference is in how Excel forms the leading term `d_1 (z + b + 1) / (4z)`
from them. No signed rounding feature explains it: 32 named stores (`flipreg.py`) and the
roundings of all 16,232 products and quotients of up to three of 16 leaves with powers -1, 1, 2
(`screen.py`: largest |t| 2.95, chance level) have weight near zero. Next: Excel rows that
isolate the leading term (b near 1, where `d_1` is small, or z small) to see which operation
the 0.35 units come from.

Later in run 8 (`flipsim.py`, `screen2.py`, `ser11.py`, `ser12.py`): a simulation settles where
the remaining error enters. Noise of sd 0.35 units put on the product before its store gives
P(flip up) by frac bin 0.06, 0.06, 0.16, 0.28, 0.42 (and 666 misses); the same noise on the
normalization after the store gives a flat 0.17 .. 0.24; Excel's rows give 0.03, 0.05, 0.16, 0.25,
0.42 (619 misses). So it is in `power * s_no * nu^2 / z` before the store. Also excluded: the
roundings of all 37,808 monomials of the 16 leaves with powers -2, -1, 1, 2 (largest |t| 3.2, chance
level); `v` and the scale both built from a stored `nu * nu`, or from a stored `1/nu`, or the
scale as `0.25 / (v z)` (each cancels to the model or scores lower); every single store in the
series under the new chain (`ser12.py`: none above 11,242). In the leading term
`d_1 (z + b + 1) / (4z)` the leaves `d_1`, `z` and the stored `b + 1` are each confirmed and `nu`
cancels exactly, so the 0.35 units are an operation Excel performs that this formula does not
contain.

Last offline checks of run 8: on fbl5's flat-top runs (b one ulp per row) the misses under the
new chain are again 1-ulp flips near the product's rounding midpoint, and independent from one
ulp of b to the next (132 misses, 4 adjacent pairs against 1.7 if independent; `flatflip.py`),
so the missing operation is sensitive to b's last bit. Moving the normalization's dropped-part
factors `EXP(d1)`, `EXP(d2)` into the product before its store scores 10,971 .. 11,068
(`t1x2.py`), so they stay with the normalization.

## 2026-12-13, lane fxd1 run 9: the run-8 screen has power, and five more classes are excluded

Offline again (the Excel service has been down since 2026-12-12 16:25 UTC), on the run-6 tie instrument
(11,861 rows) under the run-8 chain `T1 * st(power * S)`, engine 3cf3ed5f3. Scripts in
`fxd1-2026-12-13-run9/` (paths point at `dna-koderbot:~/codex-runs/fxd1/w12` and `w13`).

- **The screen's negatives mean something** (`plant.py`). Synthetic Excel answers were made by planting one
  binary64 store in `P` (of `d_1 (z + b + 1)`, `(z + b + 1)/z`, `d_1 (z + b + 1)/z`, `power d_1`, `s_no nu`),
  read through the same flip reading, and scored by `screen.py`'s statistic: the planted store gets |t| 43 to
  55 (24 to 33 with an extra Gaussian noise of 0.25 units), every other feature |t| < 2.1. On Excel's own
  rows the same features give |t| < 1. A single store, or two of comparable size, would have been seen.
  One planted store gives about 400 flips; Excel's rows give 602, so Excel's extra noise is about 1.5
  stores' worth, and none of them is a rounding of a product, quotient or the sums tried.
- **Power formations** (`pw3.py`, whole programs): with the product stored, the model's power
  `EXP(st(st(b + 1) st(LN(-ln x))))` scores 11,242; the extended product 10,782, an extended LN 10,606,
  both extended 10,577, base 2 10,201, an exact `b + 1` 10,660, LN of an extended `ln x` 10,798, an x87
  F2XM1/FSCALE split 10,782. The power is Excel's POWER (as run 6 found) and it is the one used.
- **Leading-term arrangements** (`lt.py`): 6 forms of `(b - 1)/6` times 11 of `(z + b + 1)/(4z)`, stored or
  not, and 12 expanded forms (`(b - 1)/24 + (b^2 - 1)/(24 z)`, `d_1/4 + d_1 (b + 1)/(4z)` with stores): the
  algebraically equal unstored ones tie the model (11,242), every added store loses 2 to 359 rows (the
  expanded numerators `(b - 1) z + b^2 - 1` 365 to 430), the other `d_1` forms 182 to 687.
- **A binary64 series** (`b64.py`, every switchable operation of the recurrence stored, the scaling stored
  or not): 10,297 to 10,468; leaving any one operation in the register at most 10,777.
- **Scale of the residual** (`bins.py`, `scale.py`): flat in b up to 0.7 (sd 0.25 .. 0.38) and slightly
  larger above (0.42); it grows with |log power| (0.32 below 2.5, 0.40 at 2.5 .. 3.5, 0.58 at 3.5 .. 4) but
  weakly: a term `c |lp|` in quadrature gains 8.6 in log-likelihood (c = 0.10 units), `lp^2` 12.3, and the
  miss rate is 5.6% above x = 0.9 against 5.2% below (`xnear1.py`). Too weak to name an operation.

So the 0.35 units are not a store of any product, quotient, sum or power formation the formula contains, not
a binary64 series and not a different arrangement of the leading term; they still sit before the product's
store. What is left is an operation of another kind (a different algorithm for a factor, or a second path
whose result is chosen per row). It needs Excel rows that hold one leaf fixed while another moves: fixed `b`
and stored `z` with x and a moving (is the residual a function of (b, z), the series, or of x, the power?),
and fixed x and a with b moving (the flat-top runs, which already show it changes with every ulp of b).

## 2026-12-13, lane fxd1 run 10 (offline; BETA.INV/BETAINV at tiny p, dc-n4jwx)

Scripts in `fxd1-2026-12-13-run10/` (paths point at `dna-koderbot:~/codex-runs/fxd1/w14` and fxo2's frozen
rows `~/codex-runs/fxo2/beta-ask-11.json`, `beta-live-11.json`; `rep2.py` traces them, `rep4.py` the bank).

- **The tiny-p answers are hypersensitive to the correction's last bit** (`nsim.py`): a Python re-run of
  `beta_newton_lower` against the engine's BETA.DIST (Soft-AMD probe) reproduces the engine on 370 of fxo2's
  372 rows; with a random ±1-ulp density at every iterate only 118 keep the engine's answer and 112 match
  Excel (engine 364). So Excel's BETAINV uses our density and CDF staging along almost every path.
- **No single nudge explains the misses** (`nsim2.py`): of the 8 rows the engine misses, a ±1-ulp change of
  one density or CDF on the path gives Excel's answer in 2 (both CDF nudges), none in the other 6.
- **Stop rules** (`feat.py`, `gate.py`, `bestcorr.py`): 7 of the 8 misses are the best iterate at our first
  CDF repeat; 32 rows run past a first repeat of the same crawl pattern. Tracking the best by the
  correction instead of the residual loses 435 bank rows. A stop at the first repeat only for p < 1e-253
  gains 7 and loses 1 (p 5.68e-261) on fxo2's rows and gains cb14 with no bank loss: a fitted threshold,
  not landed. `n4gen.py` makes 160 designed rows (p 1e-300..1e-235, both shapes in 1.05..200, each with a
  first repeat whose stop changes the answer); `n4ask.py` asks and judges them.
