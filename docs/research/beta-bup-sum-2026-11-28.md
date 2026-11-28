# Incomplete beta: the recurrence sum (`bup`) as Excel computes it (lb1, 2026-11-28)

Lane lb1 (Claude Fable 5.2), beads dc-j9k.55, dc-j9k.45 and dc-j9k.44. Excel 16.0 build 20625
through Touchstone (90,919 questions over two runs). Scripts, frozen predictions and compact
data: `docs/research/beta-bup-sum-2026-11-28/`. Run 1 located the fault in one stored sum and
refuted the forward loop (sections 1 to 3); run 2 read the program and landed it (sections 4 to 7,
commits fae80d8d3 and 4b0af1900).

## Result

```text
apb = a + b;  ap1 = a + 1                                     stored
c[0] = 1;  c[1] = apb / ap1
c[i] = c[i-1] * (((apb + i) - 1) / ((ap1 + i) - 1))           i >= 2; every operation stored binary64
top  = n - 2                                                  b <= 1, or y <= 1e-4, or r >= n - 1
     = trunc(r),  r = (b - 1) x / y - a                       b > 1 and 1 <= r < n - 1
     = 0                                                      b > 1 and r < 1
s = c[top];  for m = top-1 .. 0:  s = c[m] + x * s            binary64, product and sum stored
for i = top+1 .. n-1:  s = s + c[i] * exp(i * ln x)           stored product, added forward
```

One routine serves the twenty-term shift before `bgrat` (`b <= 1`) and the `b`-reduction loop
(`b > 1`). `top` is TOMS 708's index of the largest term, held one short of the end. The engine's
two earlier forms were its limits: the forward sum of stored powers is the case `r < 1`, and for
`b <= 1` an extended-precision forward sum stood in for a Horner evaluation.

| Rows (Excel 16.0.20625, frozen before asking) | Before | After |
|---|---|---|
| BETA.DIST few-bit shapes, `b <= 1` | 1,552 / 2,400 | 2,398 / 2,400 |
| BETA.DIST random shapes, `b <= 1` | 939 / 1,500 | 1,497 / 1,500 |
| T.DIST.2T | 3,319 / 4,001 | 3,963 / 4,001 |
| BETA.DIST half-integer shapes above 1 | 1,441 / 2,000 | 1,992 / 2,000 |
| F.DIST.RT, integer degrees 3..60 | 855 / 1,500 | 1,500 / 1,500 |
| BINOM.DIST cumulative | 1,261 / 1,500 | 1,457 / 1,500 |
| NEGBINOM.DIST cumulative | 818 / 1,000 | 985 / 1,000 |
| Full bank, 29 beta-family functions | 183,676 / 192,069 | 189,533 / 192,069 |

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

Run 1's reading, kept as measured. Section 4 explains its two loose ends: the "perturbation" of the
last value is the last term being added instead of nested, and the coefficient enters as a stored
array, not as a per-step ratio.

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

## 4. Reading the program (run 2)

Each step is one measurement that changed the model; counts are "the model's `S` is one of the
doubles Excel's answer allows".

1. **The last term is added, not nested (f4, f5).** On the unit-ratio rows the perturbation the
   nested model needed was regressed on the rounding residual of every step. The residuals of the
   last steps came out with one coefficient, -0.33 (sign agreement 197 of 242 rows for step 18):
   `-(1 - x)/x` at `x = 0.75`. An error that should enter the result times `x` was entering times 1,
   so the last operation is `s18 + x^19`, not `1 + x * s18`. That one change: 2,605 -> 2,836 of 2,849.
2. **The coefficients are a stored array (g1).** With the last term apart, Horner over
   `c_m = st(c_(m-1) * st(num/den))` holds 1,989 of 2,000 at `a = 12.5, b = 0.5` (the engine's form
   1,240; per-step ratio nests 1,077). Run 1 had refuted "Horner over a coefficient array" with the
   last term inside: the skeleton was one term out.
3. **The last term's power is the distribution power chain (g19, sa).** The 14 rows left at
   `a = 12.5` were all within 0.02 ulp of a rounding boundary, and the error of the last term needed
   to cross it was 0.06 to 4 of its own ulps, both signs: the error profile of `exp(st(19 * st(ln x)))`.
   On the crate's x87 backend `st(s + st(c19 * exp(19 ln x)))` holds 2,000 of 2,000 and 2,849 of
   2,849; a product left in the register 1,993; an exact power 1,986 to 1,990.
4. **The operands are `(apb + i) - 1` (E12, E14, E15, g21).** Random `a` still missed 6%, all with
   an inexact `ap1 + k` or `apb + k`; rounding modes for the additions did not help. Ladder shapes
   (`b = 1 - 2^-j`) at random `x` gave each shape's coefficient array without Horner ties: the last
   ratio before the numerator crosses a binade was 1 where the model had `1 - 2^-53` (60 of 60 per
   shape). So the sum is formed one step ahead and 1 is subtracted, `(apb + i) - 1`, except the first
   ratio, which is `apb / ap1` directly: 7,876 of 7,920 on odd-mantissa shapes beside a binade,
   1,227 of 1,230 on random shapes (was 1,174), 264 of 264 on the tie rows at `x = 0.75`.
5. **`b > 1` is the same routine, split at the largest term (E16, E17, g25, E18).** The first
   reading, one Horner for all terms but the last, won 2,481 and lost 29 of 2,527 fresh rows. Every
   lost row had TOMS's index of the largest term inside the loop (`1 <= r < n - 1`): there the model
   and the old forward sum each held about half (75 and 73 of 134). Reading `S` back on those rows
   (the engine's `S` moved by -8..8 ulp until the total matched) and scoring split positions:
   Horner over terms `0..k`, later terms forward, 146 of 146 with the real power chain (121 with an
   exact power as stand-in: the forward terms are large there, so the stand-in is too crude).
   For `r < 1` the frozen question "all forward or Horner to `n - 2`" came out 84 to 0.

## 5. Frozen predictions

| File (sha256 prefix) | Prediction | Outcome |
|---|---|---|
| `frozen-e12` 22df0d88 | RNE additions hold at least 80% of tie rows; a third rule shows | 240 of 264; no third rule at `x = 0.75` (the rule showed at random `x`, E14) |
| `frozen-e13` 113c6449 | few-bit shapes at least 99%, T.DIST.2T misses at most 1.5%, random shapes about 94%, no exact row lost | 99.9%, 0.95%, 99.8% (the text predated step 4), 2 rows lost of 14,301 |
| `frozen-e14` cf097944 | modelled coefficient arrays hold at least 95% per ladder shape | 68 to 95%: wrong, and the miss named the operand rule |
| `frozen-e15` 9a9fa53d | neither operand reading holds every shape | held; the mix is "first ratio direct" |
| `frozen-e16` 681109d9 | `b > 1` unified wins 9 of 10 touched rows, loses at most 1% | 2,481 of 2,527; lost 29 (1.15%, over the bound) |
| `frozen-e18` 5334f287 | final rule: largest term inside at least 98%; general at least 97%; `r < 1` all-forward beats Horner, held at 2 to 1 | 1,499 of 1,500; 98.0 to 99.6%; 84 to 0 |

## 6. Bank and pinned rows

Full bank per function at evidence 4ef2c244, before, after the `b <= 1` commit and after the
`b > 1` commit (`~/codex-runs/lb1/bank/compare2.txt` on dna-koderbot); no function is lower at
either step:

| Function | Rows | Matched |
|---|---|---|
| BETA.DIST | 15,793 | 10,101 -> 11,780 -> 14,642 |
| BETA.INV | 7,632 | 7,229 -> 7,333 -> 7,533 |
| BETADIST | 5,231 | 4,998 -> 5,004 -> 5,134 |
| BINOM.DIST | 71,359 | 71,042 -> 71,043 -> 71,144 |
| BINOMDIST | 3,275 | 3,135 -> 3,136 -> 3,189 |
| NEGBINOM.DIST | 3,864 | 3,736 -> 3,736 -> 3,794 |
| F.DIST | 4,498 | 3,824 -> 3,828 -> 3,900 |
| F.DIST.RT | 3,071 | 2,979 -> 2,987 -> 3,013 |
| FDIST | 4,520 | 4,207 -> 4,232 -> 4,476 |
| TDIST | 4,578 | 4,551 -> 4,574 -> 4,574 |
| 29 functions | 192,069 | 183,676 -> 185,644 -> 189,533 |

CONFIDENCE.T, T.INV.2T and TINV became exact on every row. Forty pinned witness predictions
changed, all to Excel's bits. Four hand-written pins recorded the old one-unit differences and
now assert Excel's value: T.DIST.RT at `df = 3`, T.TEST Sheet1!B70, NEGBINOM.DIST(4, 11, 0.75, 1)
and the BETA.DIST/BETA.INV Newton trajectory of dc-iuwct.51, whose root had been 1.4e-11 off.

## 7. What is left (owner dc-7me49)

- `ln B` for `min(a, b) >= 8`: 926 of the 1,151 BETA.DIST bank rows still failing, and 94 F.DIST
  cumulative rows with a degree of 80 or more.
- Small-shape arms (`min(a, b) <= 1`): 195 BETA.DIST bank rows, 181 of them by one unit.
- The T wrappers below `z = 0.7`: 38 of 4,001 fresh T.DIST.2T rows, 36 of them with `z` in
  `[0.33, 0.70)`, the complement-of-`bpser` arm (dc-j9k.75).
- BINOM.DIST.RANGE on fresh rows: 188 of 300, 84 misses above 16 ULP; the range composition, not
  the sum (dc-j9k.447).
- F.DIST density: 503 of the 598 F.DIST bank rows still failing (dc-j9k.73).
- The forward part's convergence exit (TOMS: stop when a term is at most `eps` times the sum) was
  never exercised: no measured row had a term that small.
- 44 of 7,920 odd-mantissa ladder rows and 3 of 1,230 random-shape rows miss under the Python model
  (exact last power); not re-scored on the x87 backend and not examined.

## Files

- `lbt.py` (ask log, scratch probe, exact x87 emulation over fractions), `infer.py` (reading `w`
  and `S` back), `sums.py` and `scratch_x87.rs` (the variant grammars and, from run 2, the Horner,
  last-term and split routines; the Rust one runs on the crate's x87 backend through a
  `#[cfg(test)] #[path]` module added to `excel_numeric/mod.rs`, `scratch.rs` likewise in
  `special_math_common.rs`, with a generic `call NAME args` that goes through `invoke`).
- Run 1: `e1*.py` stage isolation; `e2*.py` dyadic `x`; `e3*.py`, `e6*.py` unit ratios; `e4.py`
  bits of `x`; `e5.py`, `e7.py` coefficient models; `e8*.py` the ladder; `tri45.py` the dc-dnbcq
  rows by arm; `e*-S.json` Excel's allowed `S` per row.
- Run 2: `f1.py`, `f3.py`, `f4.py`, `f5.py` (the residual regression and the last term); `g1.py`,
  `g13.py` (coefficient array, Horner step forms); `g19.py`, `sa.py` (the power chain); `e12.py`,
  `e14.py`, `e15.py`, `g20.py`, `g21.py` (operands); `e13.py`, `e16.py`, `e16b.py`, `e17.py`,
  `g22.py`, `g25.py`, `e18.py` (fresh rows, the split at the largest term); `wr.py`, `fin.py`,
  `tri2.py` (recorded rows, final scores, what is left); `frozen-*.sha256` for the predictions
  (the frozen files themselves are in `~/codex-runs/lb1/w` on dna-koderbot).
- Bank rows: `~/codex-runs/lb1/bank-rows/` on dna-koderbot.
