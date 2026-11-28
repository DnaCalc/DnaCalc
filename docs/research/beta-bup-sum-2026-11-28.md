# Incomplete beta: the twenty-term recurrence sum before `bgrat` (lb1, 2026-11-28)

Lane lb1 (Claude Fable 5.2), bead dc-j9k.55. Excel 16.0 build 20625 through Touchstone, 36,318
BETA.DIST questions. Engine at master 193f4935f. Scripts, frozen predictions and compact data:
`docs/research/beta-bup-sum-2026-11-28/`. Nothing in the engine changed: the arm's sum is located
and partly read, not yet reproduced.

## The question

T.DIST.2T misses Excel on 420 of 4,001 random rows, all in the swapped arm `bup_140`
(`a0 = 0.5`, `b0 = df/2 <= 15`, `x0 = 1 - z` in `[0.04, 0.3]`). The arm is

```text
w     = bup(a, b, x, y, 20)            a = df/2, b = 0.5, x = z, y = 1 - z
first = st(st(st(x*y) / a) * density(x, y, a, b))
w     = st(first * S)                  S = 1 + sum_{m=1..19} c_m x^m,  c_m = prod (a+b+k)/(a+1+k)
T     = st(w + bgrat(a + 20, b, x, y, w))
```

Which of density, `first`, `S`, the product, or the seeded `bgrat` is wrong?

## 1. The fault is the sum `S` and nothing else (E1)

BETA.DIST itself gives three of the pieces as public answers at the same `z`:
`D = BETA.DIST(z, a, b, FALSE)` (the density), `P = BETA.DIST(z, a + 20, b, TRUE)` (`bgrat` alone:
`b0 = a + 20 > 15` takes `bgrat_150` with seed 0) and `T = BETA.DIST(z, a, b, TRUE)`.

Frozen prediction (sha256 `b9f4a3dc...`, `frozen-e1.json`): P at least 97% exact, D at least 90%,
T about 37% wrong with the fault in `w`. Asked: 2,000 random `z` in `[0.70, 0.96]`, `a = 12.5`,
`b = 0.5`.

| Piece | Engine = Excel |
|---|---|
| D (density) | 2,000 / 2,000 |
| P (`bgrat` alone at `a + 20`) | 1,994 / 2,000 |
| T (the arm) | 1,231 / 2,000 |

Reading `w` back: the doubles `w` with `st(w + P) = T` (one value on 1,746 rows). Test of the last
operation, with a null: is there a double `S` with `st(first * S) = w`, `first` the engine's?

| Answer used | rows with no such `S` |
|---|---|
| Excel's `w` | 0 of 1,746 |
| `w` shifted +1, -1, +2, -2, +3 ulp | 194, 178, 125, 146, 138 |

So the product is stored, `first` is Excel's, `T = st(w + P)` holds with the public `P`, and Excel's
`S` is a stored double that differs from the engine's on 766 of 2,000 rows (-4..+2 ulp). The
density, the prefactor, the final product, the final add and `bgrat` are not the fault.

## 2. What Excel's `S` is not

All counts are "the program's `S` is one of the doubles Excel's answer allows".

- **Not an accurate sum in any store order.** Every variant that carries the sum or the term in the
  register (the engine's `excel_beta_up_sum_small_b` among them) lands on the correctly rounded
  twenty-term sum, and that matches 58-62% (E1: 1,240 of 2,000 for the engine's form; 231 of 400
  for nine unrelated all-register forms). Excel's `S` is noisier than correct rounding: its error
  against the exact sum has sd 0.57-0.71 ulp (0.29 for a correctly rounded value).
- **Not the forward loop `d = ((apb+l)/(ap1+l))*x*d; w += d`** (TOMS 708 and its C translations)
  under any of 900 store/association variants, with powers multiplied, by `exp(m LN x)` or by the
  runtime `pow` (best 2,231 of 3,640 over E1+E2, the engine's own form).
- **Not a polynomial Horner over a stored coefficient array** (at most 291 of 500), not a backward
  sum of stored powers (417 of 900 on unit ratios), not `(1 - x^20)/y`, not a two-level or `x^2`
  split.
- **The dyadic witness.** With `b = 1 - 2^-53` every ratio `(a+b+k)/(a+1+k)` is exactly 1 and
  `S = sum x^m`. At `x = 0.875` the exact sum rounds to `0x401dc90ab68f03d2`; Excel's `S` is
  `...03d3` at 201 of 205 shapes. Any register accumulation gives `...03d2`; binary64 accumulation
  (forward or nested) gives `...03d3`. At `x = 0.75` every partial sum is exact and Excel is exact.
- **The bias at `a = 12.5` is not a signal in `x`.** Excel's `S` sits +0.13 ulp (z = 0.70) to
  +0.99 ulp (z = 0.95) above the exact sum at `a = 12.5, b = 0.5`, but has no bias at dyadic `x`
  over 205 random shapes (E2) and none on unit ratios (E3). It is the fixed rounding error of that
  shape's coefficients, `sum dc_m x^m`. Stored quotient times stored running product removes most of
  it (mean +0.06) but not the noise.

## 3. What it is like: a nested binary64 evaluation (E3, E6)

`b = 1 - 2^-53` keeps the arm (`b != 1`, so no `exp(a LN x)` shortcut) and removes the coefficients.
Measured on 3,000 random `x` in `[0.70, 0.90)` at `a = 7.25` and `a = 12.5` (for `x0 < 0.1` and this
`b` the dispatch goes to `bpser`, so `z >= 0.9` is out of the arm):

- Excel's `S` is a function of `x` alone: the two shapes' allowed sets intersect on 3,000 of 3,000
  `x` (one double on 2,849).
- `s = 1; repeat 19 times: u = st(x*s); s = st(1 + u)` (every product and every sum stored)
  matches 5,266 of 6,000 totals, against 4,666 for the same nesting with the product left in the
  register and about 60% at best for the forward forms (706 of 1,167 on E3).
- Where that program's last `1 + u` is exact it matches 391 of 392 rows with `S` in `[4, 5)`, ties in
  earlier steps included; where the last `1 + u` is a tie Excel takes the even neighbour on half and
  the odd one on half, following the side the exact `x*s` lies on (726 of 918). With the last step
  as `S = st(1 + x*s)` (product not stored) the program matches 5,564 of 6,000 totals (2,752 of
  3,000 `x` at both shapes).
- **The remaining 7% is not a store choice.** Allowing each of the 19 steps any of four forms
  (product stored or not, sum stored or not) leaves 134 of 2,849 `x` unreachable. On those rows
  Excel is one ulp from the program, always on the side the unrounded last value leans to and only
  when that value is within 0.19 ulp of the midpoint (30 of 30 listed; 187 flips among the 534 rows
  within 0.1 ulp of a midpoint). That is a small symmetric perturbation of the last value, about
  uniform in +-0.18 ulp of `S` for `S < 4` and +-0.12 ulp for `S` in `[4, 8)` (about `x * 2^-53`
  in absolute terms), the same at both shapes. It is not the rounding residual of any product or
  sum in the last six steps (none predicts the flips better than "never").
- With real ratios the nesting `s = 1 + r_k x s` reaches only 1,073 of 2,000
  on E1 under three product orders and all store flags, below the engine's forward form (1,240).
  How the coefficient enters the nested step is the open question.

### The ladder `b = 1 - 2^-j` at `x = 0.75` (E8, 13 shapes per rung)

At `x = 0.75` every unit-ratio partial sum is exact, so a rung shows only what the coefficient does.

- `a + b` is stored: at `j = 51` Excel's `S` is the unit sum for every `a >= 3.5` and at `j = 50`
  for every `a >= 7.25`, exactly where `a + b` rounds to `a + 1`; the exact sum for that `b` is 1 to
  2 ulp lower.
- Where the ratio leaves 1, every nested step with a per-step ratio fails: 19 forms (stored or
  register quotient, inverse quotient, reciprocal, numerator and denominator applied apart, three
  product orders) score 2 to 9 of 13 on the rung `j = 49` and stay there below; the quotient
  forms hold all 13 only on the unit rungs 53..51.
- A polynomial Horner in binary64 over a stored coefficient array, `c_m = st(c_(m-1) *
  st(num/den))`, holds 13, 9, 11, 13, 11, 9, 7, 10, 10 of 13 on the rungs 50, 49, 48, 47, 46, 45,
  44, 42, 40 (93 of 117; the nested forms 46 to 72 there), and falls to 6-9 of 13 from `j = 36` to
  `j = 1` (`b = 0.5`). Five other coefficient recurrences are below it. So near unit ratios the
  coefficients look precomputed and stored and the sum a Horner over them; how the coefficients are
  formed when the ratios are far from 1 is not read (at `b = 0.5` that program is 54% on E1).

- **At `b = 0.5` no fixed coefficient array makes that Horner fit (E9).** At `a = 12.5, b = 0.5`
  the nineteen coefficients are the same doubles on all 2,000 rows of E1. The binary64 Horner with
  the stored-quotient products matches 1,150; moving each coefficient by up to 2 ulp, one at a time
  to convergence, reaches 1,200. A program that is right on unit ratios (92.7%) and near them (79%)
  and at 57-60% at `b = 0.5` loses accuracy in proportion to `1 - ratio`: the step has an operation
  on the ratio's distance from 1 that none of the forms tried here contains.

Earlier work on the `b > 1` loop (docs/research/beta-family-2026-11-12.md, E5c) found the same
kind of residue: with every term exactly representable Excel's sum is one unit off in a band, read
there as powers formed by `exp(m LN x)`. The two loops have not been shown to be one program.

## 4. Next measurements

1. The perturbation: collect unit-ratio `x` within 0.05 ulp of a midpoint (bisect on `x` around a
   known flip) and test what decides the side: `x` versus `exp(LN x)`, the pair `(x, y)` handed in
   by a wrapper (F.DIST at dyadic degrees gives `x + y != 1`), and `b` one ulp further from 1
   (`1 - 2^-52`), where the ratio is still 1 for `a + 1 >= 4`.
2. The coefficient array (the ladder is done, E8): read `c_1`, `c_2`, ... one at a time. With
   `x = 0.75` and `b = 1 - 2^-j` the effect of `c_m` on `S` is `(c_m - 1) x^m`; choose `(a, j)` so
   that one candidate recurrence moves a stored `c_m` by an ulp and another does not, and bisect on
   `a`. Then the same at `b = 0.5`, where the engine's forward form and the Horner form both sit
   near 55-62%.
3. Then freeze the full program on fresh `(a, b, x)` over the three callers (BETA.DIST `b <= 1`,
   T.DIST.2T, the `bup_160` twenty-step shift) before touching the engine.

## Files

- `lbt.py` (ask log, scratch probe, exact x87 emulation over fractions), `infer.py` (reading `w`
  and `S` back), `sums.py` and `scratch_x87.rs` (the variant grammars; the Rust one runs on the
  crate's x87 backend through a `#[cfg(test)] #[path]` module added to
  `excel_numeric/mod.rs`, `scratch.rs` likewise in `special_math_common.rs`).
- `e1*.py` stage isolation; `e2*.py` dyadic `x`; `e3*.py`, `e6*.py` unit ratios; `e4.py` bits of
  `x`; `e5.py`, `e7.py` coefficient models; `e8*.py` the ladder; `tri45.py` the dc-dnbcq rows by arm; `e*-S.json` Excel's allowed `S` per row.
- Bank rows: `~/codex-runs/lb1/bank-rows/dc-j9k55-BETA.DIST-bup20.json` on dna-koderbot, 4,483
  questions where the engine differed (4,481 cumulative, 2 density).
