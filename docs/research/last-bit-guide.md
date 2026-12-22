# Last-bit guide: how we find Excel's numeric kernels

A working guide for agents doing bit-exact research against recorded Excel answers. It collects the
methods that have worked, the tools behind them and the traps. Started 2026-11-17 from the NORMSINV
work (docs/articles/last-bit-normsinv.md, dc-j9k.47) and the fresh-ideas review fable-1
(DnaCalc-Research/design/fresh-ideas-fable-1.md, 2026-11-09); extended 2026-11-21 from the gamma
family (docs/articles/last-bit-gamma.md, dc-j9k.60/.63/.64) and number-to-text
(docs/articles/last-bit-number-text.md, dc-b1l.25); 2026-11-28 from the incomplete beta's
recurrence sum (docs/research/beta-bup-sum-2026-11-28.md, dc-j9k.55 and dc-j9k.45, lane lb1: the
stage located in run 1, the program read and landed in run 2); 2026-12-02 from one day's fuzz and
fidelity fixes (GEOMEAN, LAMBDA depth, COUPDAYS, PV, FVSCHEDULE, UNICHAR, EOMONTH; drafts per
function in docs/articles/handbook-drafts-2026-12-02/, lane fab4); 2026-12-04 from the atanh tail of
the shared `ln(1 + u)` helper and the `bgrat` arm (dc-7me49, dc-j9k.91, dc-hywrk, lane fbl1: entries
41-46); 2026-12-04 from the beta inverse's search loop (dc-j9k.676, dc-6wdee, dc-j9k.791, dc-65vvn and dc-71ndz, lane fbl2: entries 47-58); 2026-12-06 from the test portfolio's replay of twelve fixes
(dc-fxtnv, lanes fsp1 and fsp2: entry 80). Add to it
when a method wins or a trap costs a round; keep each entry short and point at the evidence.

## Premise

Excel's kernels are small hand-written programs from the 1990s and 2000s. Find the shape of the
program first (what someone would have typed), then the constants. A match percentage is a test of a
finished hypothesis, never a training signal.

**Landing rule (owner, 2026-11-04, repeated 2026-11-10 and 2026-12-05).** Zero losses is not a veto.
A change that is closer to Excel's program and wins clearly on net lands, even when some rows that
matched before now differ. List every lost row, say why it moved (a compensating error in the old
code, a missing guard, a stage not yet found) and give each cause an owning bead. Never hold back a
better program to protect a count.

## Methods that have worked

1. **Map before guessing.** Dense windows of consecutive doubles, compared with a high-precision
   reference, give regions, edges and symmetries for free: where the error shape changes, whether
   the answer depends on the input or only on a derived stored value, whether mirror identities hold
   bit for bit. (NORMSINV: four regions and the asymmetric tails from one sweep.)
2. **Read structure where only one term matters.** At tiny or special inputs a program collapses to
   one or two terms; read those terms exactly, then the next ones at slightly larger inputs.
   (NORMSINV: Q monic, P(0) = RN(sqrt(pi)/2), q1..q3 from t < 1e-2.)
3. **Constants are a fingerprint of the method.** Compute the first measured constants for every
   plausible construction method (minimax, Chebyshev-Padé, interpolation at zeros/extrema/equispaced
   points, interval ends someone would type) and keep the method that reproduces them. Search methods,
   not coefficients. (NORMSINV piece A: interpolation at the 15 zeros of T15 on [0, 0.73].)
4. **Model the producer's own rounding.** Constants made by an ill-conditioned solve carry an error
   along the smallest singular vectors; scan that one amplitude instead of fitting every constant.
   Compute the amplitude the producer's working precision implies, and scan by distinct rounded
   coefficient sets rather than a log grid. (Piece A: alpha = -2.0e-15, a solve at about 100 bits,
   turns 436,842 matches into 656,542 of 656,542; piece B's better-conditioned system needs none.)
10. **Peel from the outside.** Before any formula, find the last stored operation: for candidate
   intermediates and last operations, count answers no stored double can produce, and run the same
   count on answers shifted a few ULP as the null. The winner makes the next intermediate nearly
   observable. (Piece B: sqrt(-ln(1-|t|)) times a stored ratio, 4 unreachable against a null of
   24,524; fable-r2.)
11. **Rank families at function level before bits.** Compare each candidate's exact error curve
   (high precision) with Excel's binned bias curve, one free constant; only the top few go to bit
   tests. (Piece B: about 500 families in seconds, the right one first.)
12. **Natural experiments.** Find inputs where one intermediate's rounding is frozen (it steps by a
   whole number of ULP) or one term dominates, and predict the shift. (Piece C's last operation,
   from one window below p = 15/16.)
5. **Store points follow source variables.** Extended-precision arithmetic with each assignment
   stored to binary64 is the usual fingerprint; enumerate store policies over plausible source lines,
   not arbitrary masks. A typed constant may be the rounding of its decimal text in extended
   precision, not binary64 (fable-1, premise 2).
6. **Qualitative signatures kill faster than counts.** Which root a solver lands on, where an error
   vanishes, whether a threshold sits on a typed literal (GAMMALN's 0.7 join), lattice/phase
   coherence of the answers on a store grid (piece A's denominator read-out).
7. **Other Excel functions are free oracles for intermediates.** Mirrors, complements, pdf/cdf
   ratios, LN/EXP round trips: ask the relative before the absolute (fable-1, premise 4).
8. **Bisect on predicates.** `bisect_edge` and `consecutive_run` find a dispatch edge in tens of
   questions (piece A's `s <= 0.5` on the stored s).
9. **Freeze, then ask.** Write predictions to a file, hash it, then ask fresh questions designed to
   split the surviving candidates (164 inputs decided p7's last bit, 164 to 0).
13. **Cancel noisy prefactors with an adjacent Excel oracle.** When a shared prefactor (like
    `poisson_mass`'s 500-ULP saddle-point grid) hides inner-loop rounding, divide two related
    Excel functions at identical arguments (`POISSON.DIST(k-1, m, TRUE) / POISSON.DIST(k, m, FALSE)`)
    to expose sub-ULP store groupings, log-prefactor slopes (`-17/16`), and `TINY = 1e-30`
    continued-fraction artifacts in one pass (`cb7`–`cb8`, `last-bit-gamma.md`).
14. **Read rounding thresholds against low significand bits and rare binades.** Period-8 threshold
    oscillation in `[+3.372, +12.122]` `ulp64(10v)` is the direct signature of a `>> 3` truncating
    shift dropping `mv & 7` before adding a truncated `Q0.64` half-ulp constant; when two
    exponent estimates agree on `99.8%` of binades, ask the 4 disagreeing binades directly with
    a frozen discriminator set (`cb9`/`nx8`, `32/32`, `last-bit-number-text.md`).
15. **Even-LSB (`LSB == 0`) signatures and single-bit bisections.** All `64/64` consecutive outputs
    having `LSB == 0` (`p = 2^-64`) pinpoints a `0.5 + (0.5 + l)` complement domain (`st200`);
    single-bit bisection at exact literals (`0.9999`, `1.1`, `1.0`) settles regime boundaries
    (`cb6`, `cb8`, `nx6`, `nx7`).
16. **Isolate the stage with the function's own public answers, then a reachability null.** When an
    arm is `st(st(A * S) + P)` and `A` and `P` are the same worksheet function at other arguments
    (BETA.DIST's density; BETA.DIST at `a + 20`, which is `bgrat` alone), read `w = T - P` back as
    the doubles with `st(w + P) = T` and count rows where no double `S` gives `st(A * S) = w`,
    against the same count on answers shifted 1-3 ulp. (lb1: 0 of 1,746 against 125-194; the
    density, prefactor, product and `bgrat` were right and the whole fault was one stored sum.)
17. **Degenerate the coefficients, not the argument.** A shape one ulp from a special case
    (`b = 1 - 2^-53`) stays in the general arm but makes every coefficient ratio exactly 1, so the
    sum is a function of `x` alone; check that with two shapes per `x` (3,000 of 3,000 agreed).
    Dyadic `x` (0.75, 0.875) then makes the powers exact: at 0.875 one answer separated register
    from binary64 accumulation.
18. **Score the correctly rounded stand-in before any store order.** If every accurate variant ties
    at the same count (58% here) the target is not an accurate sum; measure the error against the
    exact value (sd 0.6 ulp, damped like a nested evaluation, not like a forward one) and pick the
    skeleton from the noise profile.
19. **Split candidate misses by ties.** A candidate that matches whenever an add is exact and
    splits evenly when it is a tie has the right skeleton up to that step; which neighbour Excel
    takes (the side the unrounded value lies on, 726 of 918) says what was not yet rounded.
20. **Search step forms, then read the rows no form reaches.** Let every step take any store form
    and collect the rows still unreachable (134 of 2,849); what they share (always one ulp, toward
    the side the unrounded value leans, only within 0.19 ulp of a midpoint) sizes the missing
    operation before anyone guesses it.

21. **Regress the needed correction on the model's own step residuals.** When a model is right
    except near rounding boundaries, compute per row the interval of perturbation that would make it
    right and fit it against the rounding residual of each step, one coefficient at a time. A common
    coefficient across steps is a formula: here -0.33 = -(1 - x)/x said every error entered with one
    power of `x` too many, so the last term was added, not nested (2,605 -> 2,836 of 2,849; lb1 f4,
    f5). Sign agreement alone (197 of 242) is enough to see it.
22. **A refuted family may be one term out.** "Horner over a stored coefficient array" scored 58%
    with the last term inside and 99.5% with it apart. Before dropping a skeleton that scores at
    the stand-in's level, move its boundaries by one term at each end.
23. **Size the error a leftover needs, in the suspect's own ulps.** The last 14 misses all sat within
    0.02 ulp of a boundary and needed the last term moved by 0.06 to 4 of its ulps, both signs: the
    profile of `exp(st(n * st(ln x)))`, not of an exact power. The crate's power chain then gave
    2,000 of 2,000.
24. **Read a coefficient array where the evaluation cannot hide it.** Few-bit inputs at a dyadic
    argument make every Horner step a tie and the answers misleading (the model stuck at even
    counts); the same shapes at random arguments gave 60 of 60 for one changed ratio and named the
    operand rule `(apb + i) - 1`. Degenerate the coefficients, then randomise the argument.
25. **When a new form wins 98%, classify the 2% by the reference algorithm's own branch variable.**
    Every row the unified sum lost had TOMS 708's index of the largest term inside the loop; the
    split there was read from 146 rows. The published algorithm's control flow is the map of where
    a rewrite can differ.
26. **Read an inner value back by nudging the engine.** With a test-only offset on one intermediate
    (`S` moved by -8..8 ulp) the engine itself finds which values reproduce Excel's total: no stage
    algebra, and every later stage is the real code. Then score candidates on the crate's x87 backend:
    a high-precision stand-in for `exp(i ln x)` scored 121 of 146 where the real chain scored 146.
27. **Separate `>` from `>=` wrapper orientation switches at fixed points where `w + w1 != 1`.** At
    `d1 * f == d2` (`small = large = 0.5`), most beta arms give `0.5` on both outputs, hiding whether
    `f_tails` calls `I_0.5(d2/2, d1/2)` (`n >= d2`) or reflects `I_0.5(d1/2, d2/2)` (`n > d2`). At
    `(d1, d2) = (1, 1)`, the half/half arcsine arm produces `small = (2 * asin(sqrt(0.5))) / pi =
    0x3fe0000000000001` (confirmed directly by `TDIST(1, 1, 2) = 0x3fe0000000000001`) and complement
    `0.5 + (0.5 - small) = 0x3fdffffffffffffe`. Excel's `FDIST(1, 1, 1)` and `F.DIST.RT(1, 1, 1)` both
    equal `0x3fdffffffffffffe`, proving `f_tails` switches strictly at `n > d2` (`12/12` `d1 * f == d2`
    bank controls exact, `FDIST` full bank `+1 / -0`, `dc-j9k.652`, `cb29`).
28. **C statement-level x87 stores across helper returns (`rlog1` in `ST(0)`).** In TOMS 708 `basym`
    (`min(a0, b0) > 10_000`, `lambda <= 0.03 * min_ab`), `a * rlog1(-lambda/a) + b * rlog1(lambda/b)`
    cancels ~8 bits when `x ≈ 1`. Storing `rlog1` and the two products to `binary64` before adding
    drops `f` by 1 ULP (`0x402b794a7f199ddb` vs `...ddc`, magnifying to `+10` ULP in `exp(-f)` on
    `FDIST(1.01, 1901155, 785299)`), while keeping the entire subroutine in 80-bit registers misses
    other witnesses by `-1..-2` ULP. Returning `Ext80` from `rlog1_ext` (`ST(0)` on x86 C ABI) and
    storing each C assignment to `binary64`—including `E0 * t * u * summ` as one register product with
    17-digit `E0 = 2/sqrt(pi)` and `E1 = 1/(2*sqrt(2))`—matches all `5/5` recorded `basym` witnesses
    at `0` ULP with `Soft == Native` (`dc-j9k.621`, `cb29`).
29. **Check unit-shape complement formation inside `bratio` across all callers.** `f_test_kernel` passes
    `(x, y) = (df2 / den, num / den)` directly to `bratio` (which the general recurrence requires), but
    when `df2 = 2` (`a = 1.0`, `x >= 0.1`), `num / den` differs from `1 - x` by 1 ULP, magnifying up to
    `±8` ULP in `2 * exp(b * ln(...))` across binade `[0.0625, 0.125)`. Forming `1 - x` inside
    `bratio_checked`'s `a == 1.0` arm itself (like the `a == b == 0.5` arm) resolves all `4/4`
    `5..32ulp` `F.TEST` rows (`dc-j9k.641`), both `dc-j9k.333`/`.332` rows, `38/75` `F.TEST`/`FTEST`
    sweep rows (`17/75 -> 55/75`, max `8u -> 2u`), and `F.TEST` full bank `+1 / -0` (`2924 -> 2925/2927`,
    worst `2u -> 1u`; `cb29`).
30. **Solve `DBL_MIN` flush boundaries for unexposed internal parameters, and test C `*=` with a
    separated tail sum.** `HYPGEOM.DIST(s, n, k, N, FALSE)` matched `(BINOM.DIST(s, k, n/N) /
    BINOM.DIST(n, N, n/N)) * BINOM.DIST(n-s, N-k, n/N)` at `s == 0` and `s == n` while diverging by up to
    `1,032` ULP in the interior (`dc-j9k.48`, `dc-j9k.626`). Sweeping `N` with fixed ratios `s/N, n/N, k/N`
    exposed a sharp `O(100)`-ULP regime step (`N = 4892 -> 4896` at `p = 1/2`), where solving
    `B(n; N, P) == DBL_MIN` across `p = 1/4, 1/3, 1/2, 2/3` read out the exact internal saddle-point
    probability `P = max(s, n - s) / N`, `q = 1 - P`, flushing subnormal leaves and falling back to
    `P = n / N` when `BINOM.DIST(n, N, P, FALSE) == 0.0` (`20/20` orbit discriminators for `(a / c) * b`).
    In `HYPGEOM.DIST(..., TRUE)`, scanning `s = 0..70` showed `±100`-ULP jumps tracking `PMF(s)`'s noise
    up to the mean `s * N <= n * k` and the complementary mass above it. Keeping `st` separate from `1.0`
    (`pmf * (1 + st)`) and evaluating the C compound assignment `w *= (num) / (den)` (RHS quotient rounded
    before multiplying `w`) took `54/61 -> 61/61` on the scan, `22/22` on interior CDF rows, and both full
    witness banks to `100%` exact (`HYPGEOM.DIST` `3,572 -> 4,033 / 4,033`, `HYPGEOMDIST` `2,950 -> 2,954 /
    2,954`, zero regressions, `dc-j9k.626`, `cb30`). Further upper-tail readbacks on Excel
    16.0.20625.20142 established the seed's orientation. Evaluate the lower tail at
    `n - s - 1` with `N - k` failures in the population, then subtract that result from one.
    The success and failure masses have different rounding. The failure mass took
    487/537 upper CDF matches to 537/537 with zero losses (`dc-rmfh3`).
31. **Unify an overflow-boundary intermediate with the finite path instead of guarding around a rewrite.**
    `dc-j9k.500` had shown that `MIRR` overflows `#NUM!` when `positive_time_zero * growth` overflows even
    when `(-positive_npv) * growth` stays finite, and added a guard while keeping `(-positive_npv) *
    crt_pow(1 + r, n)` on the finite path. Two-flow `MIRR([-100, 110], fr, rr)` probes (no root step) still
    shifted by `±16` ULP with `rr` (`0x3fb9999999999990` at `rr = 0.1`, `0x3fb99999999999b0` at `rr ≈
    2.24`), and multi-flow rows missed by up to `512` ULP (`dc-j9k.647`, 9-bit `- 1` cancellation on a 1-ULP
    `root` miss) and `32` ULP at `n = 101`. Using the positive discount loop's own `terminal_power` for
    `growth` (matching the finance loop's `terminal_power`) and computing `-((positive_time_zero *
    terminal_power) / reinvest_base)` directly took all `25/25` sweep/bank mismatch cases to `0` ULP and
    the full `MIRR` witness bank from `3,458 / 3,475` to `3,475 / 3,475` exact (`0` regressions; `cb30`).

32. **Key a fallback on every step, not on the final value.** GEOMEAN's second route was keyed on
    "the stored product is not normal"; rows whose product went subnormal and came back read
    12,000-19,000 ulp off. Excel tests each stored step. When a dispatch reads a final value, ask
    inputs where an intermediate leaves the range and returns (dc-7zp9k, sk22: 22 -> 28 of 29).
33. **The fallback is the main route plus one step.** GEOMEAN's overflow route is not a mean of
    logarithms: the product is kept extended, reduced by `2^(trunc(e/n) n)`, stored, and rooted by
    the ordinary root. Logs in registers matched the one fuzz row (2^282) and missed 7 of 29 fresh
    shapes. Before writing a different formula for a boundary case, try the ordinary program with
    the overflowing value held wider (as entry 31, MIRR).
34. **A flush marks a store.** Excel replaces a stored subnormal intermediate by +0 (PV's
    `(factor - 1) / rate`, FVSCHEDULE's running value, PRODUCT's; earlier HYPGEOM, gamma, beta). A
    fuzz row that reads 0, or loses one whole term, at inputs near 1e-308 names the stored
    variable. Probe each candidate with a value just below and just above 2.2250738585072014e-308
    and a later factor that brings the result back into range (FVSCHEDULE(4.5e-308, {-0.5, 1e10})
    survives, with {-0.5, -0.5, 1e10} it is 0). The zero is +0 for either sign.
35. **Fit a limit as a budget, with shapes of different cost.** LAMBDA's depth 5,460 alone read as
    16,383 units at 3 per call. Three more shapes (tail call 8,190, `1+(1+f)` 4,095, self-passing LET
    4,094) gave linear equations: budget 16,382, call 2, each waiting operand 1, each LAMBDA argument
    1. A limit measured on one shape has one equation and two unknowns (dc-gvau3, fc37).
36. **An odd limit is a round limit seen through a wrap.** EOMONTH's bisected cap, year 141,071, is
    2 x 65,536 + 9,999: the year wraps at 16 bits and 10,000 is the first invalid one. Subtract
    multiples of 2^16 and 2^32 from any unexplained integer limit before recording it as a rule; 42
    fuzz rows fell to this (dc-j9k.737, pxl21).
37. **Two error codes above a limit are an order of tests.** UNICHAR above U+10FFFF is #N/A when
    the low 16 bits are FFFE or FFFF (below 2^31) and #VALUE! otherwise: the non-character test
    reads the low word and runs before the range test. When an error region has two codes, scan
    residues (mod 2^16, mod plane) and powers of two, not only the boundary (dc-j9k.746).
38. **Two calendars at 1900-02-28.** Month lengths are the true calendar's (a month-end schedule
    lands on serial 59, EOMONTH never returns 60) while the month-end *test* uses Excel's own
    calendar, where serial 59 is followed by the 29th and so is no month end (COUPDAYS(1,59,4,1) is
    92, and so is COUPDAYS(1,425,4,1), whose schedule only passes through that day). Any date
    function with a month-end rule needs rows at serials 59, 60, 61 and rows whose schedule crosses
    them (dc-j9k.750; fab4's rows in the COUPDAYS draft).
39. **Re-ask before a sweep answer becomes a rule.** One sweep record (00009555) held five
    FORECAST.ETS.SEASONALITY rows reading #NUM!. Asked again through Touchstone, the one row a lane
    checked did not recur (8 of 8, dc-j9k.756) and the four rows another lane fixed from the record
    alone do not either (22 of 22 #N/A, dc-4w7he): that fix moved the engine away from Excel. A fuzz
    record is one reading in one session; ask the representative again, singly and in serial order,
    before the failing test is written.
40. **One-line functions are double-rounded too.** A 1-ulp fuzz row on STANDARDIZE, IMSUB or
    INTERCEPT is the extended-precision result stored to binary64 (a 64-bit result on a 53-bit tie),
    not a different formula. Try the function's operations through the x87 helpers before anything
    else (dc-j9k.666, .739, .745).

41. **Measure a hidden stored value's error profile before guessing its program.** When only a
    stored sum `S = st(V + T)` is visible and `T` is a small hidden term, choose inputs where the
    exact `V + T` lies within a few ulps *of `T`* of a rounding boundary of `S` (a float128 scan
    finds them at a rate of `6 ulp(T) / ulp(S)`), ask, and tabulate Excel's side of the boundary
    against the model's integer offset from it. That reads the distribution of `T_excel - T_model`
    in ulps of `T`: for the atanh tail 0 in 66%, -1 in 30%, -2 in 4%, +1 never (1,418 rows, one
    Touchstone batch). The profile names the kind of fault before any formula does: a symmetric
    spread is a different summation order, a constant shift is a constant, one-sided and under one
    ulp is a factor rounded down somewhere early. Twelve thousand store-pattern variants had been
    scored on 30-75 tie rows without this table (dc-j9k.91, cx8-cx11).
42. **Order the flips by the model's own first rounding and read the deficit.** Sorted by the
    rounding residual `r1` of the first stored term, every row below `r1 = -0.15` agreed and most
    above `+0.2` were one lower: Excel's first term is the model's exact value less `d`, with
    `d / mantissa` centred on 1/4 (a relative 2^-54, the error of the double nearest 1/3) and
    spread by half an ulp of a number near `w/3`. That sentence is the expression: the constant
    `RN(1/3)`, multiplied into `w` and stored, then times `v`. A deficit equal to a constant's
    representation error means a typed constant; its spread says which product is stored.
43. **Search one term's expression against per-row sets of acceptable offsets.** Hold the rest of
    the model, nudge one stored term by -3..3 ulps, and keep for each row the offsets that
    reproduce Excel. A candidate expression scores by landing in the set: 23 forms of the first
    term gave one winner (`st(v * st(w * RN(1/3)))`, 1,414 of 1,418; the old form 1,336). The
    same search on the second term preferred `term1 * st(w * RN(3/5))` over every `v * w^2 * c`
    form, and two terms were enough to see the rule: a term-ratio recurrence
    `t_j = st(t_(j-1) * st(w * RN((2j-1)/(2j+1))))`, whose first step is the `RN(1/3)` form.
44. **Then generate the rows on which the survivors disagree.** On ordinary near-boundary rows
    24 step forms scored 4,110-4,126 of 4,130, no signal. A generator that keeps only inputs where
    at least two candidates give different stored sums produced 3,000 rows in seconds; frozen and
    asked, one form scored 3,000 and the next 2,575 (SHA-256 9804865f43a126da). Build the
    discriminating set from the candidates themselves as soon as two of them tie.
45. **Three callers holding three forms of one helper is a wrong shape, not three helpers.** The
    deviance divided an 80-bit power, the F density multiplied by `RN(1/(2j+1))` and the payment
    functions divided the stored power, each fitted to its own bank; cx11 had shown (36 of 36) that
    the callers share one logarithm. The recurrence replaces all three: 48-function bank
    414,202 -> 414,233 of 414,395, 0 lost, PMT at 481 separating positive rates 353 -> 481.
    When a second caller needs a different variant of a kernel, stop fitting and measure the
    kernel alone (entry 41).
46. **The same probe one level down: boundaries of an 80-bit product.** Where an answer is
    `st(P)` for an extended `P`, a test-only nudge of `P` by `k` units of its 64-bit significand
    finds the rows within `K` units of a binary64 boundary and their signed distance; Excel's side
    on those rows is the distribution of `P_excel - P_model` in units. For the direct `bgrat` arm
    (BETA.DIST, `b <= 1`, `a >= 15`, `x > 0.7`) that showed a model matching 3,990 of 4,000 random
    rows to be several units off Excel in nearly every row. Then: (a) score single stores (which
    intermediates must stay extended); (b) split the flip rate by each argument (independent of
    `b`, one-sided per shape: a shape-only factor, `exp(g)`); (c) fix shapes and vary the free
    argument to read one offset per shape to about a unit, 5e-20 in `g`; (d) compare each term of
    the model with a float128 value. Result so far: Excel's `g` is nearer the exact value than
    ours (40 of 57 shapes within 1.5 units against 18), no candidate is loss-free on the bank yet
    (docs/research/bgrat-g-2026-12-04, owner dc-7me49).
47. **Write a measured threshold in the program's own variables before fitting it.** BETAINV at
    `b = DBL_MIN` answered 0.5 when the first Newton step was below `t(a) - 0.5` = 0.25, 0.267,
    0.352, 0.465 (a -> 0, 0.1, 0.5, 0.9) and #NUM! above; five lanes tried functions of `x` and
    `a`. The step is `factor * df / density` and the density at 0.5 is `b * 2^(2 - a)`: multiplied
    back, every threshold is `factor * df = b`, here `DBL_MIN`. One line: the scaled residual is
    stored and flushes to zero (entry 34), and a zero residual ends the search. Divide a
    threshold by each factor the program has in hand at that point; a constant that appears is
    the rule. Then move the suspected constant (`b` = 1.1, 1.2, 1.4, 2, 4 times `DBL_MIN`
    separated "below `b`" from "below `DBL_MIN`" in one batch).
48. **Sample in the program's own period.** The loop divides by 3; a half-decade grid in `p`
    (`10^0.5 = 3 * 1.054`) aliased a pattern of period 3 into "about 10.5 decades, 22 powers of 3".
    With `p = b * r * 3^n` the two mechanisms separate into the two coordinates: `r` (the phase)
    decides flush or step, `n` (the count of thirdings) decides everything else.
49. **A dependence on the count at a fixed phase is a budget: count every pass.** At fixed `r` the
    answer changed from 0.5 to #NUM! between `n = 349` and `350` (two rounds of `n` thirdings) and
    near `n = 60` where a step had landed in the cdf's cliff (`n + 579 + n + 1`): one budget of
    700 over every trial of a correction. The model had counted only some trials against the same
    700 and needed three fitted exits (zero density at the start, "the backtrack count changed",
    "first step at most 1/4") to make up the difference; all three are gone and 1,998 of 1,998
    fresh rows match, numeric iterates bit for bit (before 1,286). When an iteration model
    carries several special exits keyed on the first step, suspect one wrong counter.
50. **Let the engine's own trace explain the oracle.** A temporary trace of the iterates (x, cdf,
    density, residual, thirdings, trials) on four rows showed where each #NUM! row went: into the
    cliff, back, and out of budget. No hypothesis about the exit survived until the trace was
    read; the residual-at-exit rule that scored 566 of 660 was a shadow of the count.
51. **Scale a hidden value out of the final flush with the function's own free arguments.**
    BETA.INV(p, a, b, 0, upper) multiplies the unit root by `upper` before it publishes: with
    `upper = 2^100` a root of 1e-310, which BETAINV shows as 0, reads back in full. The read-back
    also says what kind of value it is: at a root of 1e-320 the answer is exactly 2,024 units of
    2^-1074 times 2^100, so the root is a stored binary64 subnormal, not a register value ("kept in
    extended range" was the bead's guess). Bounds, scale and location arguments are free
    multipliers for any quantile.
52. **Divide the format's limits by an unexplained edge.** The start 0.5 of BETAINV(p, 1, b) was
    recorded as "a subnormal power start restarts at 0.5" from seven rows that all had `b = 4e307`.
    Bisected on `b` at three probabilities the edge is one pair of adjacent doubles,
    0x7fbc71c71c71c71b / ...1c = `DBL_MAX / 9`: the stored `9 * b` of the start formula overflows.
    As entry 36 does with 2^16: divide `DBL_MAX` and `DBL_MIN` by the edge, and by it times each
    small constant in the formula. A rule seen at one value of an argument is not yet a rule.
53. **The wrapper reads the inner value before the inner function's last step, and takes its error.**
    F.INV(p, 2, d2) next to `DBL_MIN` is `p` less 36 to 655 ulp: the chain of logarithms over the
    unflushed subnormal root, reproduced bit for bit once F.INV read the root before BETAINV's
    flush. And where BETAINV is #NUM! F.INV is #NUM! (10 of 10); our bisection fallback had
    answered 0x01edcd65... Check a wrapper on rows where the inner function's published value is
    0 or an error.
54. **Freeze the iteration to read its start.** A solver's start is invisible while Newton steps
    follow it. BETAINV with both shapes above 1 and `p` within 1e7 of `DBL_MIN` answers the start
    itself (the first correction is below the tolerance), so the A&S 26.5.20 start reads bit for
    bit. Two leftover F-quantile rows (448 and 241 ulp) were one ulp in its `w`: 64 store patterns
    on 403 rows chosen so that patterns disagree scored at most 179, the plain binary64 form 399
    and every operation as an x87 operation stored to binary64 403 (entry 40 again: where "plain
    double" scores 99%, the program is stored at every operation and the 1% are double-rounding
    ties). Look for the inputs where a later stage does nothing: a tolerance exit, a flushed
    residual, a zero step.
55. **A limit that is a finite sum names the stage that stopped contributing.** BETA.DIST(x, 1/2,
    DBL_MIN, TRUE) tends to 4.95935 b as x -> 1 where the true value grows like `-ln(1 - x)`:
    4.95935 is the sum of `1/(a + i)` for i < 20, the 20-term recurrence alone. So the asymptotic
    arm after it adds nothing there, and the question became "when does it add nothing" instead of
    "what does it compute". Compute the closed forms of each stage's limit before modelling.
56. **Bisect the edge in a second argument and fit it in the arm's own terms.** Moving `b` from
    DBL_MIN to 1e6 DBL_MIN the arm switched on at one pair of adjacent doubles per (x, a). Five
    edges gave `b_c * f = DBL_MIN` with `f = exp(-z) (1 + z) v / 6`: the prefactor `u` times the
    first correction `d_1 j_1` of TOMS 708's `bgrat`. The engine already carried that product
    (`u * s_no`, from a unit-shape rule) and it equals DBL_MIN at all five edges to 1e-13; only the
    answer on the flushed side was wrong (0 instead of the seed). An edge measured to one ulp
    tests a candidate quantity to 16 digits: print the candidates at the edge pair before
    writing a rule.
57. **Four odd readings are a sample of a wider fault: go and get nine hundred.** "The series sum
    stops one term earlier in 4 of 70 readings" had been studied on those 70. One batch of
    BETA.DIST(1/2 and 1/4, a, DBL_MIN) over a = 3e-16 .. 1e-9 differed on 301 of 900 rows, by up to
    4 ulp, and the size moved with the mantissa of `1/a` at identical term structure: so not a
    count of terms in ulps of the sum but a tolerance relative to `1/a`. Choose the family where
    the suspect stage is nearly the whole answer (here the sum is `1/a` plus a few exact terms
    `2^-n / n`) and sample it densely before modelling the odd rows.
58. **Model the read-back value, not the answer.** With the other stages known (the prefactor is
    the worksheet's own EXP, checked on 70 arguments), the doubles `S` with
    `st(st(e S) F) = answer` were a single candidate on 900 of 900 rows (entry 16): Excel's stored
    sum as an integer number of ulps above `1/a`. On that integer four families of stop rule
    (test on the term or on the power, before or after the add, a minimum count) scanned in
    seconds: only "after at least two terms, stop once the power `c_n <= T / a`" came near, and in
    the engine's own arithmetic it is exact for T in (9.96, 10.04) 2^-52. Rows placed on the
    tolerance then separated `10 * 2^-52` (152 of 152) from a typed 2.22e-15 (96). A proxy score
    on the answers (predicted against observed ulp difference) had topped out near 50% for the
    same candidates: the final products blur a one-ulp signal.
59. **Measure the distribution of the oracle's error before trying arrangements.** CHIDIST's Temme
    arm missed 1.8% of rows and five lanes had scored factor orders and store patterns of the
    correction term. Each answer bounds the term from one side; binning rows by where that bound
    sits (in term ulps from the exactly computed term) gives the cumulative distribution of
    Excel's error. It was uniform, about one ulp of `t` wide each way, where any double sum
    ending in `+ (-1/3)` errs by half an ulp. An error twice the size of the last rounding
    means an operation on a value of twice the magnitude: here a division by `1 + b_1/a`.
60. **An error that does not shrink in the limit names an operation the limit does not remove.**
    The miss rate was flat in `a` from 20 to 5000. For large `a` every series in `1/a` collapses
    onto its first coefficient and rounds correctly however it is arranged, so the error was no
    truncation or Horner order; it had to sit in something still present at `a -> infinity`.
61. **Collapse an argument to delete a loop.** At `x = a` the Temme variable `eta` is 0, EXP is 1
    and ERFC is 1: the answer is `0.5 - K / sqrt(a) * t(a)` and only the `1/a` part of the program
    is left. Rows chosen (with the engine's own trace) within two term ulps of a rounding
    boundary were each a one-sided reading: 512 of 6,000 differed, against 12 of 2,000 random.
62. **Ask which of your own roundings the oracle shares.** Write the candidate as the exact value
    times `(1 + sum of the model's relative rounding errors)` and count rows for every subset of
    those errors. Each shared rounding raises the count; a rounding the oracle does not make
    lowers it. Here `K`, `sqrt(a)`, the division and the last product raised it and the rounding
    of `t` lowered it in every subset: the fault was inside `t`, and outside it the program was
    already right.
63. **A fitted series can be the right function with the wrong program: look for the published
    algorithm with the measured error structure.** The engine's sum was eleven exact-rational
    coefficient tables fitted until 291 of 300 rows matched. Temme's 1994 algorithm computes the
    same sum by a backward recurrence `b_{m-1} = f_m + (m+1) b_{m+1} / a` and a division by
    `1 + b_1/a`; it matched 6,000 of 6,000 at `x = a` on the first try, then 19,996 of 20,000
    CHIDIST rows with the plain Horner in `eta` (the loop with a relative stop matched fewer).
    The four rows left were 2 to 13 ulps off: a different stage (`u - ln(1+u)`), visible only
    once the 350 one-ulp rows were gone.
64. **A miss rate near 1 in 2,000 to 4,000 is one double rounding: look for the intermediate that
    sits on a tie.** GAMMA.DIST's density missed 8 of 36,000 rows, the cumulative 2 of 24,000, the
    Temme arm 11 of 50,000, all "scattered". An x87 result rounded to 64 bits and then stored
    differs from the correctly rounded double only when the exact value is within 2^-12 ulp of a
    tie: once in 2,048 results, less after the stages that follow. For every intermediate of the
    failing rows print the fraction of an ulp the exact value sits at: in 11 of 11 density rows
    `sqrt(2 pi a)` read 0.4999 to 0.5001, every other operation anything. The root was the
    engine's one correctly rounded operation; Excel's is `fsqrt` and a store.
65. **A nudge that reproduces the answer names the neighbourhood, not the operation.** Moving `y`
    by one ulp reproduced 8 of 11 Temme rows exactly, one of them with `y = 128 z` exact, and the
    bead was opened as "Excel's `z` is one ulp from ours". `z` was right. `s = sqrt(y)` maps two
    adjacent `y` onto one `s` half the time, so a nudge of `y` is a nudge of `s`: the tie table
    of entry 64 showed `sqrt(y)` at 0.4998 to 0.5002 in 9 rows. Every rounding variant of the
    series (11 steps, stored, single or extended) had already failed on all 11.
66. **Build the two candidates into one switchable engine and ask only the rows where they
    differ.** With each site (three roots, six complements) behind a bit of an environment
    variable, 2,000,000 engine evaluations found the 87 rows on which any one choice changes the
    answer, and Excel settled eight sites in one question: 87 of 87 for the x87 form. Random
    sampling would have needed 400,000 Excel calls for the same rows. Sites with no differing row
    are recorded as not separated and take their neighbours' helper (entry 45).
67. **When the last rows of a kernel are another function's rows, check the callee on its own
    worksheet name.** The one row left of 30,000 was ERFC.PRECISE at 0.4529, one ulp off on its
    own; 20,000 arguments below 0.5 then gave ERF.PRECISE 12 misses, clustered at a few
    arguments. An earlier check of the callee (9,109 arguments, none differing) had been at the
    arguments of one sample; the cluster was outside it.
68. **An edge that ignores one argument and then jumps is a stored value inside a function: read
    the grid from the jump.** The flush edge of BETA.DIST in `b` (tiny `b`, x > 0.9465) was "1e-14
    off" at five points. Bisected at 24 adjacent `x` it did not move at all; over 1,536 ulps of
    `x` it jumped nine times by 640.4 ulps of `b` each, 512 units of 2^-1074, and by 512 at every
    other (x, a). A relative grid of 2^-43 at any argument is the spacing of doubles in
    [512, 1024): a stored double near ln(DBL_MIN) = -708 inside an `exp`. Relative grids name the
    magnitude of the stored value: 2^-52 times its binade.
69. **Then test the edges against the rounding boundaries of the one value that size.** For tiny
    `b` the only -708 is `ln b` (GAMMALN(b)). All 455 edges straddle a round-to-nearest boundary of
    `ln b` on the 2^-43 grid, 383 with a correctly rounded log and 72 within 0.002 of a step. No
    fit, no constant: the prefactor is `exp(b ln z - z - GAMMALN(b))`. The public function that had
    been taken for the same factor (the gamma density) was asked directly and is smooth there.
70. **The offset window of an edge is an accuracy read-out of everything else.** Against a
    60-digit value the 455 edges lie in [-256, 256) units: the rest of Excel's product is exact to
    a few units. The engine's own offsets were -4 .. -2 at four points and +220 at x = 0.999: one
    region off by a fixed fraction is a series cut short (the sixth correction is 4.9e-14 of the
    corrections there), which named the stop rule: the corrections stop on their own sum, not on
    `j` plus them.
71. **Move the edge to where the grid is fine.** With `b` near 1/2 one ulp of `b` moves the flush
    quantity by 2.5 units, so 200 edges bisected in `b` at a = 2,100 .. 22,800 read it to a unit:
    the corrections start from j = 0 (the alternative is 2e-6 away), `z` is the stored double, and
    Excel, not the engine, carries a rounding noise of 3 units there. A regression of that noise
    on sixteen candidate rounding residuals found one, the stored `ln(nu)` times `b` (r = +0.57).
    Not yet a program (docs/research/bgrat-flush-edge-2026-12-05, owner dc-7me49).
72. **Ask the rows that sit beside a rounding boundary, not random ones.** A coefficient's wrong
    low bit shows once in thousands of random arguments (ERF below 0.5: 6 of 12,000). An emulator
    of the known shape keeps the arguments at which a small change of any coefficient changes the
    answer: 1.7% of random ones, and Excel disagreed on 3.3% of those, 19% of a set aimed at one
    term. 110,000 such rows carry what 30 million random rows would.
73. **A best integer that drifts with the argument is the next coefficient.** Local searches over
    the low bits stalled at 98.6% with a leftover that changed sign twice. Scanned alone by band
    of `t`, N2's best offset ran +4, +2, 0, -1 from t = 0.01 to 0.2: the slope is N3's error
    (-2,000 ulp), the curvature N4's (+40,000), both far outside the search window. Read the low
    order where only it matters (small `t`), then the next from the drift, then search.
74. **A race between stores needs rows that can tell them apart.** On 40,000 boundary rows a
    single-rounded binary64 operation in place of the double-rounded x87 one moved at most 13 rows
    at any stage, while an unstored product moved 6,000. Count the rows a variant changes before
    reading its score as evidence for or against it.
75. **A plain `f64` expression in the port is two stores where the C statement has one.** Fresh
    random rows in a corner of the direct `bgrat` arm nobody had sampled on its own (`b` below
    0.15) missed 6 of 3,000 by 8 to 16 ulp beside the known 1-ulp ties: too large for the last
    add, so a changed input of the whole chain. A 60-digit reference said nothing (Excel and the
    engine are both up to 14 ulp from it there, the continued fraction's own walk), and the
    public leaves at the same arguments (the gamma density, GAMMALN, LN) matched 3,000 of 3,000.
    Listing, for every row, how far each stored input of the chain sits from a rounding tie put
    all the large misses at a tie of `nu = a + bm1 / 2` with the exact `b - 1` more than half an
    ulp from the engine's `bm1`: `(b - 0.5) - 0.5` written as an `f64` expression rounds the first
    difference on its own (it does not fit binary64 for `b < 1/4`), where the x87 statement keeps
    it in the register and stores once. The 80 rows of 200,000 on which the two forms differ,
    frozen and asked: 80 to 0 (SHA-256 2c08394d472026dd, dc-7me49, lane fbl5). Sample each
    argument's small corner apart from the bulk; when a miss is larger than the last operation
    can make it, tabulate the tie distances of the chain's inputs before touching its stages;
    and read every `f64` expression with two operations in a ported kernel as a question.
76. **An arm with its own threshold beside the general route's threshold is a second copy:
    delete it and score the general route.** BINOM.DIST(n - 1, n, p, TRUE) had an arm of its own
    (`-expm1(n * log1p(-q))` for `q < 0.1`), written after comparing the answer with the wrong
    relative (BETA.DIST(q, 1, n), the `a = 1` arm, 91 of 500 apart) and fitted to 499 of 500. The
    fuzzer's exhaustive batch found 9 rows, all at `p = 0.9` exactly and none within 4 doubles of
    it: an equality case, two tests that agree everywhere but at one double (`q < 0.1` against
    `p > 0.9`). Its other cluster sat at `1 - p` = 2, 12, 40 and 56 units of 2^-53, exactly the
    values where `q + q^2 / 2` is a binary64 midpoint: a logarithm stored from a 64-bit result,
    which is LN(p). Both are what the incomplete beta's `b = 1` arm already does at the pair
    (p, q). With the special arm deleted: 12,431 of 12,431 rows (12,252 before), BINOM.DIST.RANGE
    865 -> 1,101 of 1,101, and five scattered rows separated the two `expm1` graphs the old
    comment called undetermined (dc-ymjf.2.25, lane fbl5). Before fitting an arm of a wrapper, ask
    the kernel's other output and its mirrored arm; a cluster at exactly a typed constant means
    the engine holds two versions of one test; and when a set of odd arguments looks arbitrary,
    compute where the first two terms of the series land on a rounding midpoint.
77. **Read a hidden value's error as an interval per run, then ask what kind of noise fills the
    intervals.** At a flush edge each of 25 adjacent arguments is one comparison of the hidden
    value with DBL_MIN; with the engine's own unstored value printed per row, the constant offsets
    that reproduce Excel's zero/non-zero pattern form an interval per run. Simulating noise on the
    engine's margins then separates kinds of fault without a formula: noise independent per row
    empties intervals (24 of 873 at +-0.25 units; observed 5), a per-run constant does not, and
    its size is read from the share of runs outside (sd 0.55 units here). Designs that freeze one
    thing each (`nu` an exact power of two; groups sharing x; groups sharing `nu`) turn "which
    rounding is it" into yes/no questions, and planting known store errors in the engine's own
    margins says what score a true candidate would get (16 to 30 runs above zero, where sixty
    candidates scored at most one). Then make the instrument sharper before believing a "no":
    25 rows per run had read the residual as constant along `b`; runs tuned so that the hidden
    value's maximum in `b` sits on the threshold put 401 rows within a few units of it, and none
    of 25 such runs fits one constant (the two bounds cross by 0.24 to 1.42 units). Open result,
    dc-ua443: the residual of the `bgrat` correction is not `nu` arithmetic, not a function of x,
    `nu` or `z` alone, no single store, and near `b` = 0.864 it varies row by row
    (docs/research/bgrat-flush-residual-2026-12-06).
78. **Scan the edge of the normal range for every function: a refusal is cheaper to find than a
    last bit.** Where a kernel returns a subnormal the function call refuses it (a typed
    not-modelled result) unless its wrapper publishes subnormals, and Excel does one of three
    things there: answers 0, publishes the subnormal, or reports an error. For each function and
    shape, bisect the engine's own edge of the normal range in one argument, ask 40 rows around
    it and compare kinds (normal, subnormal, zero, error, refused). A corner sample of the T and F
    wrappers and four such scans (164 cases) found five rules in minutes each: F.DIST's unit-shape power is published at `d2 = 2`, a one-tail
    Student t is 0, T.DIST's density is 0 from 3 degrees of freedom, published at 2 and #DIV/0!
    at 1 where its denominator overflows, the Weibull cumulative is published (negative values
    included), PV is 0 (docs/research/far-tail-scan-2026-12-06, lane fbl5). The unit-shape arms
    publish and the interior arms flush: when a wrapper has both, key the rule on the shape.
79. **Settle a suspected binary64-against-x87 statement with Excel's own inner function.** Where
    the engine has no switch, compute the inner argument both ways outside Excel and ask the
    wrapper once and the inner function twice: CONFIDENCE.NORM(alpha, 1, 1) equalled NORM.S.INV
    at the x87 complement of `alpha / 2` on 300 of 300 inputs where the two complements differ,
    and at the binary64 one on none. The inputs are found by scanning a window of 4,096 doubles
    above a random start for one where the two forms differ (a 64-bit difference on a binary64
    midpoint, about one input in 2,000 to 4,000); the misses they cause are not small where the
    next function is steep (1,893 ulp here, 116 in NEGBINOM.DIST's mass). Six fixes of one day
    were this one statement in different kernels; the open sites are dc-bmoab.
80. **A last-bit fix does not show in the bank's counts: show it with a batch.** The engine was
    built before and after each of the twelve binomial-family fixes of smart-fuzzer-plan section
    9.4 (22 builds) and the family's 84,131 numeric bank rows replayed on each: ten fixes changed
    no row at all, and the other two changed one and the same BINOMDIST row (`2a7f56825` moved it
    one unit, `79ef88b08` moved it back). Rows chosen by cell see no more (one, two or four per
    occupied cell: 0 of 12; random sets of the same sizes: 0.8 to 1.7 expected); the plan's
    batches saw 8, and 12 with one aimed batch per missed fix (docs/design/function-test-portfolio.md,
    section 3.4, lane fsp1). So "bank unchanged" in a close note of a last-bit fix says nothing,
    and "bank +1" is a lottery ticket. Quote the gains and losses of the function's recipe batches
    before and after the change (`batch diff` once GB.2, dc-f6yns, lands), list the lost rows,
    and keep the bank for what it is good at: a named regression the next change must not break.
81. **Vary an argument the reading should not see.** PERCENTRANK at 17 to 300 significant places
    published one rank with different 15th digits: the 15 digits are read from `rank * 10^places`
    (an x87 product, stored), not from the rank. Rank formulas scored against the wrong reading
    topped at 14,963 of 15,000; with the right one the plain binary64 rank read 15,000 (lane fxd1,
    dc-97kwk). When a reading's error looks like noise below one ulp, ask the same value under
    every value of a "cosmetic" argument first.
82. **Use the oracle's own rounding function to read a hidden double.** Excel's ROUNDDOWN at the
    same places, given our rank nudged by -3..3 ulps, said which neighbour Excel's PERCENTRANK
    held on every row (366 rows +1, 94 rows -1). That located the fault (it was not the rank) in
    one batch of 5,400 questions.
83. **A duplicate value is a probe of the summation order.** TRIMMEAN with repeated values
    matched no ordering of the kept values at all (four equal values did not give that value
    back); the program sums every value between the cuts and subtracts the surplus copies of the
    cut values (2,692 of 2,692). Feed data with ties to any trimmed, ranked or sorted reduction.
84. **An answer that depends on the order of the inputs names a one-pass program.** PERCENTRANK's
    #NUM!/#DIV/0! for distances beyond DBL_MAX changed with the order of two equal-role values
    (216 of 216 permutations): the first overflowing value met in the given order decides.
    Permute the inputs of any row whose error class surprises before fitting a rule on sorted data.
85. **Ask which way Excel broke each exact tie, stage by stage.** Boundary rows include many that
    sit on an exact binary64 tie at some Horner stage in our arithmetic. Excel resolved N's ties half
    to even as we did, but D's last three sums the other way in 7.5% to 19% of tie rows, at a rate that
    ran smoothly with x and vanished near two points. Same inputs round the same way, so the stage's
    exact value was off by a polynomial in t whose roots are where the rate vanishes; its value at
    t = 0 (one ulp of D2) set the scale. That move ran to millions of ulp in D5, out of reach of every
    local search, and took ERF below 0.5 from 164,518 to 173,554 of 173,674 boundary rows and 60,000 of
    60,000 fresh ones (dc-j9k.6; `ties.c`, `cubic.c` in docs/research/erf-low-bits-2026-12-05).
86. **Search in the moves the data can see.** After the tie reading, ERF's last 96 boundary misses
    each came back by flipping one of D's late sums, yet no single coefficient moved them (the score
    fell on both sides of D5). A local search whose moves add a small polynomial in t, with random
    roots, to a Horner tail of N or D reached all 169,674 rows in a few thousand steps, and three
    seeds agreed to an ulp except where the data leave a coefficient free (D5 over 52 ulp: take the
    middle). Moves shaped like the error converge where coordinate moves stall (`poly.c`).
    **Better: solve, do not search.** The middle was wrong by 165 ulp of D5 and one of D4, and 30 of 70
    later questions showed it. When every operation is stored and monotone, each answer bounds every
    stage exactly. Carry the bounds back to the last few coefficients, solve those as a linear
    program, then evaluate every candidate in the small box that is left. That says how many tables
    fit, not only that one does; ask Excel at the arguments that part them (dc-51lkt, 2026-12-22, the
    last section of the same README: 11,347 of 11,347 fresh answers).
87. **Feed every reduction a sum whose last addition cancels.** SUM and AVERAGE set a final
    addition to 0 when its result is 50 binary exponents below the left operand (`adjust_final_sum`).
    Which other functions do that is a per-function fact: random data almost never shows it. Seven
    values ending `2^53 - 1, -2^53` showed Z.TEST, ZTEST and DEVSQ centre on AVERAGE's adjusted
    mean (fuzz 3,535 and 3,315 Z rows; DEVSQ 4 of 1,500 cancellation-rich rows), while TRIMMEAN keeps
    the residual (21 of 1,500, where lane fxd1 had copied AVERAGE without such a row) and VAR, STDEV,
    AVEDEV, SKEW, KURT and T.TEST matched either way on those samples (dc-tj4vd, lane fxd1).

88. **Track the rounding error when moving a product into logs.** On the rescaled bup_160 path,
    let `p = st(a LN(x))` and `hi = st(p - ln B)`. Recover the dropped term with
    `st(p - (hi + ln B))`, keeping the inner sum at 64 significant bits until the subtraction.
    Then use `st(st(hi + LN(sum)) + dropped)`. The direct series multiplies by `EXP(dropped)`.
    Adding one to the dropped term only approximates this factor. It fails when the subtraction
    absorbs all of `ln B`. Group the ties by which partial sum hits the midpoint. In the original
    rescaled sample this identified the last addition and resolved all 155 ties, with 610 of
    612 answers matching overall (dc-a5vur, lane fxd1).
89. **A loop whose only exit is exact equality hangs where its step settles one ulp off.**
    GAMMA.DIST's lower continued fraction stops at del == 1.0. Once the shape absorbs x / beta and
    the step count, del is a * st(1/a), which is 1 - 2^-53 for some shapes (1e175, 7.86e186), and
    Excel has no step cap: those calls run past the worker's deadline while shapes 1e3 .. 1e160
    answer at once (dc-4pn60, lane fxd1). Compute the settled step for the rows that hang before
    blaming their magnitude, and hold such rows in the fuzzer instead of losing its batch.

90. **Subtract the small corrections first.** When no ordering of additions to a large total
    reproduces the answer, try a pair whose difference can be stored at its own scale. For
    `m = min(a, b) > 8` and `M = max(a, b)`, ln B ends by adding the Stirling correction
    `s(m)`, then the stored difference `st(s(M) - s(st(m + M)))`. Choose pairs where adding
    and subtracting those last two terms separately predicts a different result. At two x
    values for each of 180 such pairs, both beta CDFs agreed with the stored difference on
    all 360 inputs per name (dc-7me49, dc-666py).
91. **Test a strict comparison at a double rounding.** For the small-shape beta decision
    `st(a LN(x)) < LN(0.9)`, find products just below the midpoint between the limit and its
    next more negative neighbor. Rounding first to 64 significant bits reaches the midpoint.
    Storing it chooses the even limit, so the comparison fails. Direct binary64 multiplication
    missed 423 of 480 central CDF values per name and none of their 960 immediate neighbors.
    Check the inverse on the same probabilities. See [the beta calculations and worksheet
    tests](../articles/handbook-drafts-2026-12-02/BETA.DIST-lnB.md) (dc-666py).

## Traps we fell into

- Guessing a whole formula and checking bits: an almost-right shape scores badly and teaches little.
- Fitting many ill-conditioned constants to answers: reproduces the function to half an ULP and few
  bits (fn6's 12-coefficient least squares: 2,105 of 5,000).
- Estimator bias read as signal (fn7's denominator read-outs 2-4 % low until calibrated on emulated
  answers; a lattice peak that was the output grid).
- Comparing against stale committed tables when counting gains and losses.
- A family that scores below the correctly rounded stand-in means the target function is wrong, not
  the constants (fn7 scanned piece B's constants for hours with the wrong target).
- Reachability counts without a null: "12.8 % unreachable" meant little until shifted answers
  showed what a wrong hypothesis scores (10-20 %); some "all reachable" results are vacuous.
- Blaming the solver step before ablating the starting proposal (`nx6` tested alternative root
  steps and thresholds before bisecting `a = 1` and finding Goldstein Algorithm 451).
- Power-of-two test blind spots and accidental error cancellation: factoring `a_0 = 1` out of
  `gratio_cf` passed `2,000/2,000` at `a = 2` while failing 60% of general shapes (`cb8`); fixing
  a `-1` ULP forward `wk[]` error exposed a previously cancelled `1`-ULP inverse difference (`nx6`).
- A store-order grammar over the wrong skeleton: 900 variants of the forward `d = r*x*d; w += d`
  loop all scored 52-62% because the sum is nested and binary64 (lb1). When the best variants are
  the all-register ones, stop enumerating stores.
- A bias that was the shape's own coefficient rounding (`a = 12.5`: +0.1 to +1.0 ulp, growing with
  `x`) read as a signal in `x`. Vary the shape with `x` fixed before modelling a bias.
- A relative of the answer that goes through another arm: `b = 1 - 2^-53` with `x0 < 0.1` is
  `bpser`, not the recurrence (33-ulp "errors" until the dispatch was checked).
- Reading a residue as a new operation. "A symmetric perturbation of the last value, 0.18 ulp wide"
  (lb1 run 1) was the last term added in a different place; no operation was missing. A residue
  that grows with the size of the stored intermediates is a misplaced operation.
- Rounding-rule scans for a wrong operand expression. Seven rounding modes for `apb + k` and
  `ap1 + k` all scored below round-to-nearest because the expression itself was `(apb + i) - 1`;
  both operands rounding the same way hides the difference on most rows (common-mode), so every
  variant ties at the same count.
- A count quoted in a close reason from before the final rule (lb1: 7 of 10 where the trace said 9
  of 10). Re-run the tool after the last code change, then write the number.
- A fix written from a fuzz record with no Excel on the host (1822694e8, SEASONALITY #NUM!): the
  record's answer was not Excel's rule and the engine left a matching state for a wrong one
  (dc-4w7he). "Inferred from the fuzz answer, not re-probed" in a close note is a debt: the
  Touchstone re-ask costs seconds from any lane host.
- A route that fits the one row that prompted it (GEOMEAN logs in registers, exactly 2^282) taken
  for the rule. A power-of-two answer is the least discriminating witness there is; ask 30 shapes.
- An unexplained cap kept as measured (the 141,071 year limit stood for weeks and 42 fuzz rows).
- Hand-typing hex literals or copying prototype tables without checking (`GRATIO_RECIP_FACTORIAL[18]`
  in `cb7_candidate.c` / `nx7`; hex bits in `nx8`). Always verify table bits against the definition.
- Labels read through a second model. Excel's stored sum was inferred from the answer by engine
  nudges and then compared with a C re-implementation: six "misses" of 4,130 were artefacts of that
  chain (a double-rounded add, an ambiguous nudge). Score the final candidate end to end through
  the engine against Excel's own bits (7,223 of 7,223) before chasing a residue.
- A coincidence read as a stop rule. Two leftover rows both had a last term of 3.000 ulps and
  suggested an early exit; 2,723 rows chosen so that dropping the last term changes the sum showed
  Excel keeps terms down to 0.501 ulp. The leftovers were the second term's form.
- A shell loop over `"lo hi"` pairs in zsh (no word splitting) handed the generator one argument
  and it ran until stopped; a piped generator killed by `timeout` loses its buffered output.
- A per-function call budget on the answer service ("excel-deadline-budget: 6 calls ran past their
  deadline within 60 min") stops a function for every lane for the hour. The legacy name of the
  same kernel (BETADIST for BETA.DIST, GAMMADIST for GAMMA.DIST) is budgeted separately. fbl5
  spent both on 2026-12-06: a broad BETA.DIST sample (shapes log-uniform in 1e-3 .. 3e3, x to
  within 1e-8 of 0 and 1) holds calls that run past the deadline, and a later BETADIST batch of
  10,000 flush-edge rows hit the same wall. Ask 50 rows of a new region first, keep batches of
  slow functions small, and stop at the first refusal.
- A rule read in the limit of one argument. "First step at most 1/4 answers the start" was
  `2^(a - 2)` at `a = 1e-12`; it was kept for `a < 1/2` only and a second rule invented above.
  Measure a threshold at three or more values of every argument before it becomes code.
- Bank rows written against a scratch variant of the kernel, and error answers under a key the
  harness does not read (`expected_error`; it reads `expected_bits: "error:Num"`). Rows go to the
  bank only against the committed kernel, in the format `witness.rs` documents.
- A probe grid at one value of a hidden argument. The cdf at `b = DBL_MIN` matched Excel on every
  x below 0.99, and at `b` = 2 to 1,000 DBL_MIN it answered 0 on 466 of 580 rows above 0.9465:
  the fitted exits had been tuned at the one `b` the bead named. Vary each argument by small
  factors (2, 3, 4, 10, 1e3) around a special value before trusting a match there.
- A stop rule that is right wherever it was tested. "Stop when the stored sum no longer changes"
  was confirmed on 30 separating rows at ordinary shapes, where it coincides with the tolerance on
  the power term; at first shapes below 1e-9 the two part and it was 1 to 4 ulp high on a third of
  the rows. A stationarity stop is what any tolerance looks like from inside its usual regime:
  look for the regime where the tolerance binds first.
- A pinned "known difference" test. Four readings were pinned as "one ulp high" so that a gain
  would fail the test; it did, and that is how the gain was confirmed. Keep such pins, and say in
  the comment which bead owns the difference.
- A candidate that gains on tie-concentrated rows and is neutral on random rows (3,990 -> 3,990,
  four gained and four lost) is a partly right change: classify the lost rows before landing it
  (+7, -2). Losses are evidence about the program, not a veto (see the landing rule).
- **Scoring an edge by the answer far from it.** The first edge scorer compared the engine's
  answer at the edge with Excel's answer at `b` = 40,000 DBL_MIN to a tolerance of 1e-6 and called
  135 edges wrong. The answers differ there on purpose: above the edge the arm's pieces come in
  one by one as each rises above DBL_MIN (4.3668261 b, then 4.3668577 b from 3e4 DBL_MIN, ...),
  and the engine already had all of it. Score bit for bit on the rows Excel was asked.

- Counting a variant on the recorded-difference rows alone (cbn1, ETS): those files hold only rows
  that differed, so a variant cannot lose anything there. An uncentred seasonal start gained 26
  recorded rows "with no losses" and lost 1,300 bank rows; judge the bank per row
  (`cargo xtask witness judge --func F --bank full --trace rows.jsonl`) before reading a gain.

- **A probe literal that Excel reads to 15 digits.** Subnormal probes k * 2^-1074 written with a
  16-digit k (2^50 = 1125899906842624) reach Excel as k cut to 15 significant digits (...620): a
  "2^-48 relative deficit" in GAMMA.DIST's quotient above 2^-1024 and an odd T.INV edge just above
  2^-1023 were that, not Excel's arithmetic (dc-0nrwp, lane fxd1). Compare with what the compiler
  reads from the same formula text (it keeps 15 digits too), never with the intended k.

## Toolbox

| Tool | Where | Use |
|---|---|---|
| Touchstone Excel answer service | tools/excel-service | batched questions, `bisect_edge`, `consecutive_run` |
| x87 store emulation | docs/research/normal-inverse-central-2026-11-17/fx87.py, fn7-emu.c | exact extended-precision Horner with stores |
| Phase-coherence denominator read-out | fn7-dread2.py | read Q(s) and (P-Q)' from dense windows |
| Null-direction scan | fn7-nullscan.py, fn7-nullfine.py | perturb an ill-conditioned solve along its smallest singular vector |
| Method fingerprint scan | fn7-fam4.py | first constants of candidate construction methods |
| Regime replay, preimage intersection, relative-oracle checklist | fresh-ideas-fable-1.md, cross-cutting tools | proposed, partly built |
| `lastop` last-operation preimage scan with a shifted null | fable-r2 w/reach2.c, reach3.c | find the outermost stored operation |
| `family-rank` exact-error ranking against the bias curve | fable-r2 w/biasfit3.py | rank target/variable/split/nodes families |
| `producer` + `finescan` | fable-r2 w/precA.py, finescan.py | emulate the producer at a stated precision; distinct rounded sets |
| `noiseprof` window error sd | fable-r2 w/noiseprof.py | step fingerprints of shifted variables (a filter, not a proof) |
| Frozen-rounding windows | fable-r2 w/q2, w/q3 | one-number dependency tests |
| Stage read-back (`wc`, `scands`), unit-ratio and dyadic probes | docs/research/beta-bup-sum-2026-11-28/infer.py, e3.py, e6*.py | read a stored factor back from a public total, with a shifted null |
| Variant grammar on the crate's own x87 backend | beta-bup-sum-2026-11-28/scratch_x87.rs, sv.py | a `#[cfg(test)] #[path]` module: 900 programs over 3,640 rows in seconds; fractions in Python take minutes |
| Per-step form search with unreachable rows | beta-bup-sum-2026-11-28/e6k.py, e6m.py, e6s.py | which rows no store pattern explains, and what they share |
| Residual regression | beta-bup-sum-2026-11-28/f4.py, f5.py | fit the needed perturbation on each step's rounding residual; a shared coefficient names the misplaced operation |
| Generic `call NAME args` and `callx` in the scratch probe | beta-bup-sum-2026-11-28/scratch.rs, e13.py, e16.py, e18.py | any worksheet function through `invoke`; before/after/frozen/ask in one script; `callx` also returns recorded inner calls |
| Inner-value offset read-back | beta-bup-sum-2026-11-28/e17.py | a test-only env offset on one stored intermediate; the engine finds the values that reproduce Excel's total |
| Bank trace triage | `cargo xtask witness judge --func F --bank full --report r.json --trace t.jsonl` | per-row actual and expected; split what is left by regime before naming an owner |
| Hidden-term boundary probe (`gen.c`, `exp1.py`, `an2.py`), per-term offset-set search (`fbl1_t1.c`, `fbl1_t2.c`), candidate-separating generator (`gen2`, `exp3.py`) | docs/research/atanh-tail-2026-12-04/ | read the error profile of a hidden stored term, then one term's expression, then freeze rows on which the surviving forms disagree |
| 80-bit boundary probe (`bg_ties.py`, `bg_ask.py`), store-mask and input-nudge scorers (`bg_score.py`, `bg_cover.py`), per-shape offsets (`bg_shape.py`) and float128 term check (`gtrue.c`, `bg_true.py`) | docs/research/bgrat-g-2026-12-04/ | read how far an extended intermediate is from Excel's, which factor carries it, and each term's share |
| Boundary-row generator (`gen.c`, `gen2.c`, `gen3.c`), coefficient scans by band (`scan1.c`, `pref.c`, `grid2.c`), low-bit searches (`srch.c`, `anneal.c`), store race (`race3.c`, `fin.c`), tie direction by stage (`ties.c`), coordinated polynomial move (`cubic.c`), polynomial-move search (`poly.c`) on the host's x87 (`emu.h`) | docs/research/erf-low-bits-2026-12-05/ | read the low bits of a rational's coefficients once its shape is known |
| Parallel edge bisection (`bis.py`, `bisa.py`, `bisb.py`), exact flush quantity in 60 digits (`edge2.py`, `bd.py`, `bd2.py`), rounding-boundary test (`c1.py`), residual regression on edges (`reg.py`) | docs/research/bgrat-flush-edge-2026-12-05/ | bisect hundreds of edges in one batch per round; read a stored value's grid from the jumps; score a candidate on both sides of every edge |
| Flush-edge runs and per-run offset intervals (`d1.py`, `d4.py`, `d2.py`), noise simulation (`d8.py`), frozen-argument designs (`d9.py`, `d11.py`, `d14.py`), store candidates and planted-store power check (`d5.py`, `d6.py`, `d13.py`, `d15.py`, `d16.py`), input tie tables (`a5.py`, `a7.py`) | docs/research/bgrat-flush-residual-2026-12-06/ | size and kind of a hidden value's error from one-bit comparisons; which arguments it depends on |
| Corner samples (`t1.py`, `r1.py`), rows on which two forms differ (`n1.py`, `n2.py`), far-tail scans around DBL_MIN (`s1.py`, `s3.py`, `s4.py`, `s5.py`) | docs/research/far-tail-scan-2026-12-06/ | find refusals, flush rules and binary64-against-x87 statements across functions in minutes |
| Phase-and-count grid for a thirding loop (`p = b * r * 3^n`), iterate trace, old-readings re-score | ~/codex-runs/fbl2/w (ask.py, score.py, tr.py, oldscore.py), test `dc_j9k_676_scaled_residual_flush_and_trial_budget_match_excel` | separate a flush window from a trial budget; read where an iteration spends its trials |
| To build next | fable-r2 review section 3 | additive-lattice (gcd) reader, equality-at-boundary scorer for `bisect_edge` switch points, preimage-chain tester for iterative solvers |

The fable-r2 scripts live in ~/codex-runs/fable-r2/w on dna-firehorse; copy the ones a lane uses
into the function's research folder when it lands.

## Per stuck case: what the transferred method tries first (fable-r2, 2026-11-17)

- **ETS period rule:** collect exact switch points with `bisect_edge`, score candidate statistics by
  equality at the switch points (no fitted threshold); first test invariance to dropping the first or
  last k points (window phase matters).
- **GAMMALN [0.7, 3):** read the answer grid near the roots 1 and 2 (a last subtraction leaves answers
  on multiples of ulp(U)); its binade jumps size the cancelled terms; then peel y + V.
- **Incomplete beta arms:** last-operation scan for the final multiply over prefactor shapes with a
  null; then one-term regimes (b = 1, b = 2); the stop tolerance where k vs k+1 terms flips a bit.
  2026-11-28 (lb1): the recurrence sum is read and landed for both loops (Horner up to the
  largest term over stored coefficients, later terms forward as `c_i * exp(i ln x)`). The form of `ln B` above
  eight and the small-shape logarithm comparison landed in `595249365` (dc-7me49). See methods
  90 and 91 for tests that separate the competing operations.
- **YIELD:** apply each candidate update map to Excel's own answer (the true map leaves it fixed within
  the stop rule; its preimage chain reaches a typed seed); the which-root signature first.
- **CHIINV at large df:** preimage test for a stored cube x = st(df * st(st(c*c)*c)) and its orders,
  with a shifted null, before extending any fitted formula.

## Findings from the Student t leaves (lx5, 2026-11-29)

- **bpser's term factor (dc-j9k.329).** BETA.DIST(x, a, 1/2) and the Student t tails missed Excel by
  1 to 3 ULP on 1-4% of rows with 0.4 < x < 0.7 (long series), none below. Read as a sum problem
  first (the needed `+1` offset on the stored sum, 93 of 123 misses), then tried store policies and
  term-factor shapes over one public function with the wrapper removed: the factor
  `x * (0.5 + (0.5 - b/n))` formed first and multiplied into the running term, every operation
  stored, with the sum started from the stored `1/a`, matches 11,986 of 12,000 random rows (the
  old `((n - b) x) / n` 11,877; TOMS' own `c*(0.5+(0.5-b/n))*x` 11,878; an extended-precision
  running sum 5,769). The 14 left are all at x > 0.7 (bup and bgrat arms). Full bank
  4,790,869 -> 4,790,934 of 4,794,330, no row lost (BETA.DIST +23, BETA.INV +12, FDIST +9,
  BETAINV +4, TDIST +3, T.DIST +3, T.DIST.2T +5, T.DIST.RT +4, T.INV +1, F.DIST +1).
- **Method.** (1) Run the wrapper against its public inner function (T.DIST.2T against
  BETA.DIST(z, v/2, 0.5)): same miss rate means the inner kernel, not the wrapper. (2) Bin misses by
  input region before reading bits (x below 0.4 exact, 0.4-0.7 missing: it is the number of terms).
  (3) A uniform offset on `ln B` fixed 82 of 209 but broke 294 of 600 good rows, and per-df the best
  offset was 0 everywhere: an offset that helps some rows and breaks others is not the right
  intermediate. (4) A store-policy mask over the series' seven intermediates (128 variants) moved at
  most 24 rows; the term-factor *shape* was what mattered. Try shapes before store points.
- **Scratch probe.** `crates/calc-func/examples/lx5_probe.rs` (not committed; any function with
  array arguments through `invoke`) and a Python driver that asks Touchstone and compares per row.
  Temporary env-var switches inside the kernel (offsets, store masks, form numbers) let one build
  test dozens of variants; remove them before the commit.
- **Paired t is built from the two samples' moments (dc-j9k.329).** Fresh paired T.TEST rows missed
  Excel on 20-25% (1-15 ULP) while y = 0 rows were 99.9% exact: the tell was a control population
  where one input is trivial (y = 0, y constant). The statistic is `(mean x - mean y) /
  sqrt(((vx - 2 cov) + vy) / n)` (`vx`, `vy` sample variances, `cov` the centered cross sum over
  n - 1), not the mean and variance of the differences. Enumerated 36 variants (4 mean forms, 9
  variance/se forms) on 6,000 rows over integer and random doubles, n = 3, 5, 6: 5,991 of 6,000 for
  this one, next best 5,858; the old form about 4,700. Bank T.TEST 2,950 and TTEST 2,951 stay exact.
  Constant-difference and identical samples still give #DIV/0! in both (1,500 edge rows).
- **EXP misses are extended-precision ties (dc-j9k.62, .72, .80).** One sentence found it: take
  every miss of a leaf (36 of 400,000 random arguments, 3 of 60,000, 11 bank rows) and compute the
  pipeline's last extended value exactly. Every one of the 46 distinct arguments has low 11
  significand bits 0x400 (a tie) or 0x3ff/0x401 on the correctly rounded 64-bit `(2^f - 1) + 1`;
  Excel's store goes the other way from ours (+1 and -1 about equally, no relation to the sign of the
  exact residue). So Excel's extended F2XM1 or add differs from the correctly rounded value by one
  extended ulp in roughly 9% of arguments, visible only on a midpoint (9e-5 of arguments). Native x87
  here (AMD EPYC) and the soft backend agree on all 46: a Zen 2 F2XM1 model cannot be read from this
  host; the step for the Ryzen is in the lane's RUN-ON-WINDOWS.txt. Consequence: the 1e-4 tails of
  GAMMA (8 of 10 bank-miss inputs differ at EXP(f ln x)), WEIBULL and POISSON are this leaf. Method
  worth reusing: for a rare-miss leaf, print the low bits of the exact extended intermediate for
  every miss before building any model.
- **log1p next to 2^-52 (dc-j9k.222, PMT/PPMT/IPMT).** Probing with rows where two candidate models
  *differ* (the other rows prove nothing) located the regime in minutes: scan u = f * 2^-52 over f,
  ask Excel through 40 PMT rows per f, keep the rows where the stored-`2 + u` and extended-`2 + u`
  forms disagree, and count which one Excel follows. Then a per-f offset read-back on the logarithm
  (40 of 40 for one unique ulp offset at every f) showed that where both models coincide *both* can
  be wrong: Excel's quotient `u / (2 + u)` is stored rounding toward zero for 0.5005 T < u <= T and
  -1.0005 T < u < -0.5005 T (T = 2^-52), to nearest for T < u < 1.0005 T, and the stored sum applies
  elsewhere (7,950 of 7,950 rows over 53 f values, 600 of 600 at u = T for each of PMT, PPMT, IPMT).
  The edges 1.0005 = 1 + 2^-11 are bracketed between 1.0004 and 1.001, not found. Lesson: after a
  two-model scan, re-ask with the winner and list every f that still fails; the coincidence zones hid
  a third behaviour here.
- **BINOM.DIST mass misses at large n (dc-j9k.76, lx6).** Fresh Excel 20625: n 100..1500, 20,000 rows
  19,984 exact; n 30..1500, 100,000 rows 99,912 exact (88 misses, all 2^k ulps of the exponent, k = 0..3).
  The size of each miss is one ulp of the stored product `2x * atanh(v)` (|.| 128..256) in the
  deviance series; the other deviance is in series too, with u = |x-np|/(x+np) of 0.1..0.2 on 63 of 88.
  Thirteen staging variants of the tail loop and the sum (store or keep in registers: w, power, term,
  tail, sum, the three products, the sum of near; later stop; ext-equal stop) were scored on all
  100,000 rows: none fixes a miss without breaking more (best: tail unstored fixes 37, breaks 172;
  w unstored 25 / 48; stores of `near` change nothing). Termination is not the cause. Next idea:
  the series is not Excel's literal loop above u ~ 0.1 (Excel's own routine, 0.2 range), so fit the
  term count by u before more staging variants. Rows: ~/codex-runs/lx6/bank-rows/.
- **POISSON.DIST (lx6).** k 30..120: mass (FALSE) 19,974 of 20,000, misses the same exponent-ulp
  class as BINOM; cumulative 19,736 of 20,000 (249 are +-1 ulp, 1.3%, the sum arm, dc-j9k.42's).

## Reviews

When a hard function is stuck, or right after a breakthrough, a short bounded fresh-eyes review
(Claude Fable 5.2, read-only, a few discriminating questions allowed) looks for the missing piece and
for the rule that generalises to the other stuck cases. Its results land here and in the bead.
