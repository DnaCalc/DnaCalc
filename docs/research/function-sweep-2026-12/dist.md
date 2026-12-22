# DNA Calc distribution and error-function review

**Checkout reviewed:** `9b01dcf2f`  
**Scope:** All 25 requested worksheet functions. Read-only review, with no changes, builds or test executions. I did not obtain fresh Excel answers.

## 1. Executive findings

The most important numerical repair is the **shared error-function rational approximation below 0.5**. Its coefficients were partly obtained by fitting Excel answers. A subsequent set of deliberately chosen inputs disproves the fitted table. The operation order has substantially better evidence than the low coefficient bits.

Most of the other distribution kernels have identifiable published algorithms, extensive measurements of their arithmetic, and meaningful exact-bit tests. I would retain those algorithms. Several earlier reviews describe implementations that have since changed.

There are **117 entries in `known.md`** under the 25 requested spellings. My classification is as follows.

| Cause | Rows | Confidence |
|---|---:|---|
| ERF low rational, unresolved coefficient bits | 30 | High |
| ERF tiny arguments and worksheet error behaviour | 22 | High that the present behaviour is wrong, low on the underlying mechanism |
| Missing formula floating-point status classification | 21 | High |
| POISSON.DIST logical argument and status interaction | 1 | Medium |
| T.DIST zero-degree density precedence | 6 | High |
| GAMMA.DIST zero argument with subnormal scale | 2 | High for the observed case |
| COTH sign lost before raised-status evaluation | 2 | High |
| Gamma inverse zero-probability precedence | 4 | High for the observed cases |
| Ordinary argument-reading precedence, assigned to the other lane | 29 | High |
| **Total** | **117** | |

The source is `~/codex-runs/sweep280/known.md:99–104,115–131,142–144,213–265,701–717,722–730,4125–4148,4236–4242`. The distinction between ERF's 22 functional errors and 30 last-bit errors is also recorded in `~/codex-runs/sweep280/LIST.md:301`.

The count excludes the additional known `BINOMDIST` and `GAMMADIST` rows because those spellings were outside the requested list. Their shared implementations should receive the same repairs (`known.md:109–110,719–720`).

### Source references

For compactness, the following abbreviations are used throughout. Line numbers refer to the reviewed checkout.

| Reference | File |
|---|---|
| `D` | `crates/calc-func/src/catalogue/distributions.rs` |
| `M` | `crates/calc-func/src/catalogue/math.rs` |
| `FS` | `crates/calc-func/src/float_status.rs` |
| `N` | `crates/calc-func/src/ported/normal_dist_common.rs` |
| `S` | `crates/calc-func/src/ported/special_dist_family.rs` |
| `G` | `crates/calc-func/src/ported/beta_gamma_stats_family.rs` |
| `C` | `crates/calc-func/src/ported/chi_f_t_family.rs` |
| `B` | `crates/calc-func/src/ported/special_math_common.rs` |
| `P` | `crates/calc-func/src/ported/discrete_dist.rs` |
| `X` | `crates/calc-func/src/ported/excel_numeric/x87_chains.rs` |
| `NX` | `crates/calc-func/src/ported/normal_log_family.rs` |
| `W` | `crates/calc-func/tests/witnesses.rs` |
| `AR` | `crates/calc-func/tests/fixtures/argument-reading.txt` |
| `K` | `~/codex-runs/sweep280/known.md` |
| `LB` | `docs/research/last-bit-guide.md` |

I distinguish recorded Excel results from descriptions of earlier experiments in source comments. The latter are useful evidence, but I have not independently repeated their experiments.

---

## 2. How the functions compute their answers today

Throughout this report, `st` means an x87 precision-64 operation followed by a binary64 store, `RN53(RN64(...))`. This distinction matters even for elementary addition and multiplication. The implementation provides native and software versions of these operations (`ported/excel_numeric/mod.rs:756–781`).

### 2.1 ERF and ERFC

| Function | Current calculation | Source |
|---|---|---|
| ERF | One argument evaluates `erf_approx(x)`. Two arguments subtract the two separately evaluated endpoints using x87 subtraction. A subnormal interval difference may be published. | D:370–384, S:10–25 |
| ERF.PRECISE | The same single-argument approximation, through ordinary result publication. | D:386–389, S:27–32 |
| ERFC | For `abs(x) <= 0.5`, subtract the stored positive ERF from 1. Otherwise use the upper ERFC approximation. Reflect a negative argument with `2-positive`. Flush a subnormal result. | D:390–393, S:48–67 |
| ERFC.PRECISE | Directly calls the ERFC kernel. | D:394–397, S:69–71 |

#### The three rational approximations

| Magnitude | Calculation | Evidence and assessment |
|---|---|---|
| `0 ≤ x ≤ 0.5` | `t=st(x*x)`, degree-4 numerator and degree-5 denominator in `t`, `st(st(x*N)/D)` | **Clear fitting.** N:29–81,83–140 |
| `0.5 < x ≤ 4` | Degree-9/10 rational in `x`, multiplied by `EXP(-st(x*x))` | **Clear fitting of low coefficient bits**, with substantial independent support for the rational's shape. N:143–169,197–251 |
| `x > 4` | Degree-8/9 rational in `x`, same exponential multiplication | **Clear fitting of low coefficient bits**, with some coefficients observationally indistinguishable from neighbouring values. N:171–195,205–251 |

Every Horner multiplication and addition is stored. The lower approximation flushes its `x*N` product before dividing. The upper approximation returns zero once the exponential vanishes, avoiding evaluation of overflowing polynomials (`N:83–96,131–140,231–251`).

**Which constants are suspect?**

* `ERF_N` and `ERF_D`, particularly `N3`, `N4`, `D2` through `D5`. The comments describe coordinated changes, including millions of ulps of movement in `D5`, and ultimately choosing the middle of an undetermined interval (`N:29–81`, `LB:551–564`).
* `ERFC_MID_N`, `ERFC_MID_D`, `ERFC_TAIL_N`, `ERFC_TAIL_D`. The leading digits have a minimax derivation. The remaining bits were obtained by searching against 1,076,000 answers (`N:205–230`).
* The approximate crossover at `0.89523*DBL_MIN` is **not** a separately fitted switch. It follows from the stored product with `N0` (`N:121–137`).

There is no remaining special correction for a particular ERF input in the current evaluation body. Earlier claims of such a correction and ignored ERFC witnesses are stale. The current ERFC witness test is active (`S:457–488`).

### 2.2 Gamma, chi-square and Poisson

| Function | Current calculation | Source |
|---|---|---|
| CHISQ.DIST | Truncates degrees to `k∈[1,10^10]`. CDF is `GAMMA.DIST(x,k/2,2,TRUE)`. Positive-x density uses the same gamma density. At zero the density is `#NUM!`, `0.5`, or `0` for `k=1`, `2`, or greater. | D:136–141, C:5–13,31–65 |
| CHISQ.INV | Same degree restriction. Calls the gamma inverse at shape `k/2`, scale 2. | D:150–153, C:86–96 |
| CHISQ.INV.RT | Truncates degrees without the left inverse's upper ceiling. At `k=1` uses squared inverse ERF of the stored complementary probability. At `k=2` uses the exponential inverse. Otherwise solves the upper gamma ratio directly. | D:154–157, C:98–157 |
| CHIINV | Same right-tail implementation. | D:158–161, C:98–157 |
| GAMMA.DIST | CDF divides by scale, dispatches shape `0.5` to ERF and shape `1` to the exponential CDF, then uses incomplete gamma. Positive-x density is the stored generalized Poisson mass at `alpha,x/beta` times stored `alpha/x`. | D:267–272, G:641–749 |
| GAMMA.INV | Shape `0.5` uses squared inverse ERF, shape `1` uses `-log1p(-p)`. Other shapes use AS 91, Goldstein or Wilson–Hilferty starts followed by Halley iteration. Applies scale last. | D:279–282, G:752–985 |
| GAMMAINV | Same gamma inverse. | D:283–286, G:938–985 |
| POISSON.DIST | Rejects negative counts before truncation. Count zero returns `EXP(-mean)` before testing the mean. Positive-count density uses generalized Poisson mass, cumulative uses `Q(k+1,mean)`. | D:337–342, P:613–647 |
| POISSON | Same Poisson implementation. | D:343–348, P:613–647 |

#### Incomplete gamma

`gratio_checked` is a substantially adapted DiDonato–Morris **Algorithm 654**, from the NSWC/DCDFLIB family (`B:7–22,239–416`).

| Region | Present algorithm |
|---|---|
| `a<1`, `x<1.1` | Alternating series when `x≤0.5` and `a ln x≥-ln 2`, or `x>0.5` and `a-x≤0.25`. Otherwise a lower continued fraction. |
| `a<1`, `x≥1.1` | Poisson prefactor and upper continued fraction. |
| `1<a≤20`, `a<x≤30`, integral or half-integral shape | Finite Horner sum. The half-integral version adds ERFC of the staged square root. |
| Other `1<a≤20` | Forward series for `x≤a`, upper continued fraction otherwise. |
| `a>20`, `0.7<x/a<1.3` | Temme central expansion. |
| Remaining `a>20` | Lower fraction below `x=1.1`, forward series up to `a`, upper asymptotic series above `a`. |

Sources: `B:266–415,431–539,542–625`.

The small-shape series stores each successive recurrence term, stops when the sum no longer changes, and combines the sum with `expm1`, `exp` and `a*EXP(GAMMALN(a))`. The modified Lentz fractions use `TINY=1e-30` and equality of the multiplier to 1. The Taylor series uses `term/sum≤2^-52`. The central expansion computes `u=(x-a)/a`, `r=u/(2+u)`, then the logarithmic correction series and the backward Temme recurrence before combining the result with ERFC (`B:281–334,431–539,558–625`).

**Assessment.** I found no convincing input-specific table here. The reciprocal factorials, half-integer recurrence coefficients and Temme coefficients have mathematical definitions (`B:39–99`). The source header is obsolete where it describes half-integer ERFC evaluation through recursive GRATIO and the central expansion as having no ERF implementation. The actual paths call the shared error functions (`B:24–36,127–129,608–612`).

The 10,000-step continued-fraction limits deserve separate handling. They are engineering bounds. The source reports lower-fraction exhaustion in regimes with zero mass, and the guide describes actual Excel hangs in this region (`B:466,501–512`, `LB:581–586`). They should not become an asserted Excel iteration count.

#### Gamma inverse

The strongest evidence supports keeping the current iteration graph.

* Start with AS 91's power estimate when `2a < -1.24 ln(p_lower)`. Its exponent is evaluated as `((ln(p_lower)+GAMMALN(a))+ln(a))/a`.
* For other shapes above 1, use Goldstein's ACM Algorithm 451. With `f=1/(2a)` and `u=z sqrt(f)`, evaluate the seven coefficients `A[k]+f*(B[k]+f*C[k])` by stored Horner and form `a*((c*c)*c)`.
* Otherwise use the Wilson–Hilferty estimate `a*EXP(3*LN(c))`.
* Switch the residual to the complementary probability strictly above `0.9999`. Keep the first iterate attaining the smallest absolute residual.
* Use the unfactored correction `2df/(2pdf-df*((a-1)/x-1))`. A failed Halley denominator takes a Newton correction. The step is undamped. Zero density returns the current iterate. The stored change in the iterate determines the relative stopping condition.
* The nominal 105-step limit has a residual acceptance condition and still permits the final stationary-step check.

Sources: `G:522–590,752–935`. Exact evidence includes `G:1916–1944,1952–1992`, `C:1270–1300`, `W:1732–1759,1981–2006`.

The right-tail chi-square comment describing a damped solver is outdated (`C:144–146`, contrasted with the implemented calculation at `G:910–934`).

**Doubtful special-casing:** `huge_shape_inverse_error` constructs `shape*A0³` independently of the actual start, checks `1.1*(2*start)` and calls the Poisson mass at that approximate start before the solver runs (`G:593–629,956–958`, `C:116–121`).

The two overflow boundaries have persuasive operational explanations. Their exact neighbouring words are tested (`G:992–1010`). The concern is the duplicated solver setup and its unconditional use on ordinary shapes. I would preserve the measured errors while reducing this to one shared initialization path. An earlier assertion that CHIINV simply returns Goldstein's estimate above a large fixed degree is disproved by `W:1732–1759`.

The shape-half inverse shares the four-piece normal inverse. Its central degree-7/7 table includes a measured `-2e-15` displacement along the least-determined interpolation direction. This is a plausible finite-precision construction with independent validation, although its literal provenance remains uncertain. The other pieces are a degree-7/5 interpolant, a degree-9/9 Padé approximation and the AS 241 tail (`NX:190–252,314–340`). Do not conflate these inverse coefficients with the inaccurate forward ERF table.

#### Poisson mass

The mass follows Loader's saddle-point method. At `x≤1.1` or `lambda≤1.1` it instead forms `x*LN(lambda)-lambda-GAMMALN(x+1)` by compensated subtraction, exponentiating the separate discarded terms. Above the join it evaluates

\[
\frac{\exp(-s(x)-D(x,\lambda))}{\sqrt{2\pi x}}.
\]

The deviance uses a stored `v=(x-lambda)/(x+lambda)` and switches to its atanh series for `|v|≤0.2`. Each tail term is formed by multiplying the preceding term by the stored ratio involving `v²` and successive odd integers. The final combination retains register precision across selected additions (`P:7–35,93–141,292–331`, `X:105–140,608–629,646–693`).

The `1.1` switch has adjacent-double witnesses (`P:1360–1395`). The Stirling table for small integral arguments is a truncation to 16 decimal places, with a ten-term series and recurrence elsewhere (`P:51–87`). These are supported numerical rules.

The older deviance misses in `LB:805–816` should not be treated as proof that the current recurrence still fails on those inputs. Later test rows explicitly exercise the corrected recurrence (`W:2102–2136`).

The count-zero, negative-mean result is peculiar, but directly supported by the recorded examples at `P:614–625`. Retain it.

### 2.3 Beta, F and Student t

| Function | Current calculation | Source |
|---|---|---|
| BETADIST | Checks shapes and bounds, handles actual endpoints, computes a stored normalized coordinate and calls regularized incomplete beta. Flushes the coordinate if subnormal. The unit-second-shape CDF may publish a subnormal power. | D:250–260, G:7–30,46–129 |
| BETA.INV | Reflects probabilities above 0.5 and exchanges shapes. Uses an A&S start and AS 109-style damped Newton search. Multiplies the unflushed root by the width, flushes that offset and then adds the lower bound. | D:52–57,261–263, G:146–289,324–515 |
| F.DIST | CDF computes two independently stored beta coordinates, orienting the smaller one first. Density uses a Stirling- and logarithm-based normalization with a compensated exponential. | D:170–174, C:159–333 |
| F.INV | Reflects above 0.5, solves for the unflushed beta root, then forms the F quantile using four logarithms and a compensated exponential. | D:183–186, C:350–402 |
| T.DIST | CDF uses the two-tail incomplete beta probability, halved and reflected according to the sign of x. Density has separate Cauchy and degree-two forms, then a Stirling/deviance form. | D:196–203, C:418–559 |
| T.INV.2T | Halves probability before validation, flushes subnormal halves, reflects above 0.5. Degree one uses a stored tangent and x87 reciprocal. Other degrees use the beta inverse and one of two square-root transforms. | D:220–223, C:614–672 |
| TINV | Same two-tailed inverse. | D:224–227, C:614–672 |

#### Incomplete beta

The controlling algorithm is DiDonato–Morris **Algorithm 708**, with measured changes to branch choices and arithmetic (`B:629–647,1206–1495`).

The important branch points are:

| Condition | Calculation |
|---|---|
| `a=b=0.5` | Arcsine formula, switching coordinate at `x=0.9`. |
| `b=1` | `EXP(a LN(x))` through 0.9, then the `-expm1` complement. |
| `a=1` | Direct complementary power from 0.1 upwards, `-expm1(b log1p(-x))` below. |
| `max(a,b)<2^-104` | `b/(a+b)` and `a/(a+b)`. |
| Either shape at most 1 | Reflect above 0.5, then choose power series, 20-step recurrence and gamma expansion, or direct gamma expansion. The additional joins include 0.1, 0.2, 0.3, 0.7, 0.9 and shape 15. |
| Both shapes greater than 1 | Reflect according to the stored signed distance from the mean. Choose power series or recurrence for `b₀<40`, with `b₀x₀≤0.7` selecting the series. Use the central asymptotic expansion for `min(a₀,b₀)>10000` and `λ≤0.03 min(a₀,b₀)`. Otherwise use the continued fraction. |

Sources: `B:1249–1365,1403–1484`.

The power series forms the factor `x*(0.5+(0.5-b/n))` before multiplying the current term. The recurrence uses Horner evaluation through the largest term, followed by forward summation. The continued fraction is a modified Lentz evaluation of the DiDonato–Morris fraction (`X:1441–1472,1564–1648,1651–1668`).

**Areas requiring scrutiny:**

1. **The `2^-970` treatment.** This is `DBL_MIN/EPSILON`, a genuine representational boundary. However, its tests are scattered among the gamma expansion, the recurrence caller and its rescaling path, with both strict and inclusive comparisons (`B:1131,1194–1197,1444–1483`, `X:1525–1561,1796–1825,1850–1876`). The individual cases have evidence. I am uncertain that the current collection is the smallest rule.
2. **The `bgrat` correction.** The code constructs a compensated, separately stored correction, then adds the gamma tail and recurrence seed. Its polynomial table is derived from the expansion of `(sinh(t)/t)^(b-1)` (`X:1764–1770,1879–1886,1931–1963`). This is legitimate mathematics. The zero-correction and seed-discard conditions need more independent separators.
3. **The `0.99` joins.** The density exchanges coordinates when `x>0.99`, while the gamma expansion switches logarithm at `x≥0.99` (`B:1040–1051,1139–1145`). Preserve the distinction until tested exactly at equality.
4. **Safety limits.** The power series stops after one million terms, and the continued fraction after 10,000 iterations (`X:1464–1470,1606–1648`). These are unproven as Excel limits.
5. **The asymptotic leading term** calls ERFC, so it inherits that table's uncertainty. The measured staging is `st(EXP(st(z*z))*ERFC(z))`, with zero ERFC checked before the exponential multiplication (`X:486–505`). Replacing it with the scaled rational alone would discard evidence.

The tiny-shape threshold has particularly good adjacent-double evidence at `W:157–180`. The beta density and logarithm also share the Stirling and recovered GAMMALN approximations (`P:180–229`, `B:975–1029`, `ported/excel_numeric/gammaln.rs:3–14,24–70,183–195`). I found no failing row identifying their coefficients as the cause.

#### Beta inverse

The start uses A&S 26.5.20 when both shapes exceed one. Otherwise it uses the chi-square-derived proposal from A&S 26.4.17, or the lower power estimate. The midpoint restart when `9*b` overflows has a measured one-ulp boundary (`G:157–289`).

The Newton solver has two budgets, 500 completed steps and 700 attempted corrections. It divides the correction factor by three until the step is acceptable, stores the scaled residual and retains the strict best point. Its stopping test squares numerator and denominator separately where possible, using a logarithmic calculation otherwise (`G:293–464`).

The following deserve separate confirmation.

* Initial endpoint replacements `1e-6` and `1-1e-6` (`G:359–364`).
* The tolerance `10^max(-300,-26-10/a²-2p^-0.2)` limited by `EPSILON²`, and the `1e-300` step floor (`G:344–355,423–429`).
* The extra division by three when the product of successive corrections overflows **and** the stopping test used the direct squares (`G:410–426`). This is the most suspicious local inverse condition. The comments report distinguishing captures, so removing it without a better model would be unjustified.
* The strict best-residual and stalled-step exits are supported by explicit tests (`G:2519–2548,2611–2631`). The complete trial budget also has independent evidence (`LB:280–305`).

I found no remaining arbitrary bisection recovery in F.INV. It uses `beta_inv_unit_root(...)?` and propagates the failure (`C:353–387`). This supersedes the earlier claim in `~/codex-runs/cfr2/out/T04-beta-f-t-binomial.md:130–141`.

#### F.DIST

The CDF forms `n=st(d1*x)` and `r=max(n,d2)/min(n,d2)`. It stores both `1/(1+r)` and `r/(1+r)`. At equality it takes the left-primary orientation. Reconstructing the second coordinate with subtraction can change the answer (`C:247–304`).

For the density, the exponent changes form at `d1*x>d2`. The running subtraction sequence is:

1. Stirling error of `d1/2`.
2. Stirling error of `d2/2`.
3. Negative Stirling error of their sum.
4. `ln(2 sqrt(pi))`.
5. The logarithmic normalizer.
6. Negative of the x-dependent exponent.

The exponential of the accumulated rounding error is divided by x before multiplying the exponential of the main sum (`C:189–239`, `X:182–203`).

This has unusually good evidence from exact ties at `C:1224–1242`. I see no justification for replacing this density. Its cumulative code inherits the shared ERF approximations, but I found no independent fitted F.DIST constants.

#### F.INV and Student t

F.INV uses the unflushed beta root, reflected above `p=0.5`. It takes the logarithm of the root via `log1p` when its complement is below `0.375`, combines the logarithms in their recorded order and flushes only the final quantile (`C:355–387`). `C:1934–1963` contains direct evidence distinguishing this from reading the published beta inverse.

T.DIST's density has two exceptional degrees:

* `v=1`: `1/(PI()*(1+st(x*x)))`.
* `v=2`: `POWER(2+st(x*x),-1.5)`, which can publish a subnormal.

For larger degrees, it subtracts Stirling corrections and the normalizing deviance. Below `x²/v=1`, it obtains the logarithmic power through another deviance computation. From equality it takes the ordinary logarithm. The density admits degrees above the CDF ceiling (`C:423–506`).

T.INV.2T and TINV have a real and surprising domain extension. Halving first allows the reflected negative quantile for `1<p<2`. At one degree the zero-probability pole is `#DIV/0!`. Above one degree the corresponding error is `#NUM!`. For the beta transform, the direct coordinate is used through `2q=0.9`, then the complementary coordinate (`C:614–672`). The exact half-subnormal and reciprocal controls at `C:996–1018,1749–1765` support keeping those rules.

### 2.4 Binomial and hypergeometric

| Function | Current calculation | Source |
|---|---|---|
| BINOM.DIST | Signed count validation, truncation and signed-32 upper limit. Endpoint powers for zero or all successes. Interior mass uses Loader's saddle point. Cumulative takes the complementary output of `I_p(k+1,n-k)`. | D:316–319, P:145–162,234–275,378–437 |
| BINOM.DIST.RANGE | Single count uses the mass. Multiple counts use a lower-CDF difference, switching to an upper-tail difference when the lower CDF exceeds 0.9. A negative difference triggers upward mass summation. | D:324–328, P:440–566 |
| HYPGEOM.DIST | Three binomial masses at a common saddle-point probability. CDF sums adjacent mass ratios downwards, reflecting above the mean. | D:349–354, P:649–758 |

**BINOM.DIST.** The stored exponent order is `s(n)-s(k)-D(k,np)-s(n-k)-D(n-k,nq)`. The normalizer is applied through the running compensated exponential. The zero-success mass uses `log1p(-p)`, while all successes uses `LN(p)` (`P:145–162,234–275`, `X:143–180,288–334`).

The `p=1,k=0,FALSE` error is recorded. The seemingly odd decision to retain the full beta route at `k=n-1` has strong support. An earlier special arm gave incorrect answers (`P:395–405,426–436`, `LB:471–480`). Keep the general route.

**BINOM.DIST.RANGE.** The vulnerable conditions are:

* The tiny-probability adjustment depends on whether the fourth argument was supplied, even when the two supplied counts are equal (`P:470–497`).
* A multi-count interval beginning above zero returns zero if the **stored** complement is one (`P:503–508`).
* A nonzero subnormal end mass can produce `#DIV/0!` when used as a tail operand, despite being publishable on its own (`P:440–465,512–535`).
* Only a **negative** CDF difference triggers mass summation. A zero difference is retained (`P:543–565`).

These conditions look suspicious in isolation, but the neighbouring inputs at `W:953–1038` and `P:1268–1298,1764–1786` support several of them directly. I would consolidate the representation of a tail and its storage state before attempting to remove conditions.

**HYPGEOM.DIST.** With `s` successes from sample size `n`, population successes `k` and size `N`, its mass is

\[
\left(\frac{B(s;k,p)}{B(n;N,p)}\right)B(n-s;N-k,p),
\qquad p=\frac{\max(s,n-s)}N.
\]

Each binomial leaf flushes subnormals. If the denominator becomes zero, retry with `p=n/N`. The CDF uses the lower tail when `sN≤nk`, otherwise the reflected lower tail with `n-s-1` and `N-k`. Each weight multiplies a separately stored quotient, and the accumulated tail remains separate from 1 until the end (`P:653–719`).

This unusual choice of `p` is **well supported**, including the denominator crossing at population sizes 4892 and 4896 (`P:1725–1759`, `LB:159–176`). I would check the `i128` mean comparison against Excel at large integral inputs and independently verify `.min(1.0)` at the end of the lower tail (`P:685,719`). Neither is presently shown to be fitted.

### 2.5 COTH and TANH

**TANH** uses the stored SINH numerator. Below magnitude 1, its denominator is formed from the two stored `expm1` values, their stored sum, addition of 2 and division by 2. At and above magnitude 1 it calls COSH, which uses the EXP pair. The final division is x87-stored. The catalogue saturates nonfinite results and flushes a subnormal result (`M:204–212`, `ported/tanh.rs:3–13`, `ported/sinh.rs:4–20`, `ported/cosh.rs:4–10`).

The shared `expm1` uses the argument directly through `2^-52`, Kahan's `(EXP(t)-1)*t/LN(EXP(t))` correction below magnitude 1, and the plain difference thereafter (`ported/excel_numeric/mod.rs:611–650`).

**COTH** takes the x87 reciprocal of the TANH kernel, returns `#DIV/0!` at zero, and saturates a nonfinite reciprocal to the argument's sign. The catalogue currently flushes the argument before choosing the special result for a raised floating-point status (`M:156–171`, `ported/coth.rs:4–13`).

The clear-status numerical composition looks legitimate. The raised-status subnormal rule is explicitly provisional in the source and contradicted by the newer negative answers (`M:159–161`, `FS:1009–1049`, `K:142–144`).

The floating-status description of COTH as `1+2/(EXP(2x)-1)` is also inconsistent with the actual kernel (`FS:320–322`). That identity would have a different rounding graph. Retain the reciprocal composition until fresh interior measurements separate the alternatives.

---

## 3. Known failures, grouped by cause and repair

### A. The low ERF rational has incorrect constants

**30 rows. Certain about the affected calculation, uncertain about the exact missing coefficients.**

All 30 numerical disagreements are in `K:236–265`. Reading the listed decimal answers back as binary64 gives:

| DNA Calc relative to Excel | Rows |
|---|---:|
| +1 ulp | 19 |
| +2 ulps | 11 |

All are in the same direction. The change from one to two ulps largely follows the output binade around 0.5.

For example:

| Input | Excel bits | Current bits |
|---|---|---|
| A36 | `3fdfe8fdb1ee8680` | `3fdfe8fdb1ee8682` |
| A70 | `3fe01e565d74c06c` | `3fe01e565d74c06d` |

Source: `K:236,265`, with binary64 conversion of those values.

The exact A70 input is identified at `N:69` as `0.4810646433958563`, bits `3fdec9c35ba96a2c`. At this point, increasing the stored denominator by one binary64 unit explains the observed answer. That is a useful discriminator, not evidence that the denominator should always be increased.

The decisive contradiction is already documented at `N:67–73`. Moving `D5` alone requires at least +24 ulps for A70 but fewer than +15 for A57.

**Likely Excel rule.** A single degree-4/5 odd rational on the low interval with every elementary operation stored, including the numerator's multiplication by x before division. The historical source of its coefficient table remains unidentified. The recorded comparison rejects a direct substitution of Cody CALERF or fdlibm (`N:29–40,98–119`).

**Smallest replacement design.**

1. Keep the existing shared low-interval evaluation graph.
2. Recover the coefficient construction independently of the 30 mismatches. Test rational minimax, interpolation and finite-precision generation against the measured leading coefficients and their Taylor relations.
3. Use consecutive-double windows to infer the allowed intervals for the stored Horner partials. Separate numerator ties, denominator ties, `x*N` ties and final division ties.
4. Require one coefficient vector and one rounding graph to satisfy disjoint sets of boundary constraints. If the constraints are inconsistent, reconsider the polynomial basis or store placement.
5. Validate on fresh disjoint windows including inputs near but outside the current problem band.

The existing denominator and upper-band witness sets are valuable regression controls (`N:398–468`). The guide explains the underlying tie experiment at `LB:551–564`. Another score-maximizing coefficient search would repeat the defect.

The mid and upper ERFC tables have much stronger surviving evidence, including independent numerical witnesses (`N:483–524`, `S:417–488`). I would improve their derivation or establish equivalence classes separately. The 30 ERF misses provide no reason to perturb those two tables.

### B. ERF incorrectly accepts some tiny arguments

**22 rows. Mechanism unresolved.**

`K:214–235` includes single- and two-argument calls, reversed pairs, a tiny endpoint beside 1, and calls inside ordinary arithmetic. Excel returns `#NUM!` where the current implementation returns zero, `2.5107269871883548e-308`, or an ordinary ERF value. The `IFERROR` observation also shows an error where the engine produces a value.

The current implementation will evaluate essentially any finite numeric endpoint. Its only low-end rule is the flush of `x*N` (`D:370–384`, `S:17–25`, `N:131–137`).

The B20 layout identifies B4 as the least positive subnormal constructed by subtraction and B6 as `2^-1026` (`~/codex-runs/cfr2/out/B20-bonds.md:183–185,222`). I could not establish all the later `fx-fn-dt3-*` layouts from the permitted records, so I would not assign exact magnitudes to every B-cell in this cluster.

There is genuine conflicting evidence. The earlier observations in `N:121–125` report zero for ERF of several tiny arguments. The existing question layouts include both power expressions and constructed subnormals (`tools/xtask-harness/cell-context/functions-ERF.json:1–24`, `functions-R3-DIST-ERFSUB.json:1–17`).

**Likely rule.** The ordinary ERF worksheet entry has a distinct error/status check associated with tiny operands or arithmetic underflow. Its numerical result also has the independently measured product-flush rule. The precise source of the additional error is unproved.

ERF is in `FORMULA_CHECKS`, whereas the three related spellings are in `FORMULA_PASSES` (`FS:565–575,614–624`). That makes the worksheet status an essential experimental variable. A blanket subnormal rejection in `erf_approx` would threaten CHISQ.DIST, GAMMA.DIST, ERFC and the normal CDF.

**Repair:** isolate the worksheet entry's status handling first. Introduce a kernel arithmetic outcome carrying an exceptional condition only if fresh tests show that the ERF evaluation itself raises it. Keep the pure numerical approximation independently callable.

### C. Floating-point status missing from the formula table

**21 rows. Certain.**

* POISSON: all 11 rows at `K:4126–4136`.
* POISSON.DIST: nine rows at `K:4139–4142,4144–4148`.
* GAMMA.DIST: `K:703`.

The faults contain the precise distribution function IDs. The function implementation is present, but `float_status::met` refuses an operation absent from all three tables when the status is raised (`FS:369–389`).

The recorded direct results, including `0.4231900811268434`, and the diagnostic results 1 and 11 establish that these distributions pass the formula status onwards (`K:4127–4136,4139–4148`). Their criterion behaviour is classified separately (`FS:448–475`).

**Repair:** add the evidenced ordinary-formula pass classifications, including GAMMADIST's independent observation at `K:720`, and retain criterion classifications.

A search of the current formula tables reveals **five other requested functions** with no classification:

* CHISQ.DIST
* CHISQ.INV
* F.INV
* HYPGEOM.DIST
* BINOM.DIST

Sources: `FS:565–625`, with the refusal at `FS:388`.

I predict that these also pass formula status, but measure each before adding it. The existing classification of BINOM.DIST.RANGE is insufficient evidence for BINOM.DIST.

### D. POISSON.DIST's cumulative flag raises status

**One row. Probable.**

`K:4143` gives 1 for `=POISSON.DIST(1,2,C1)*0+IFERROR(ROUND(5,0)*0,1)` where DNA Calc gives 0.

The flag conversion currently calls `coerce::logical` without recording whether that operation raised the floating-point status (`D:337–341`, `catalogue/kit.rs:330–333`, `coerce.rs:231–241`). The explicit status-raising operation is separate (`FS:111–119`).

The likely cause is logical testing of the exceptional numeric value, followed by the distribution passing the raised status. Correcting the missing POISSON.DIST classification alone cannot explain the row.

This is a handoff to the shared-reader lane once the flag's precise input is reproduced. Do not give POISSON its own alternative logical reader.

### E. T.DIST density tests zero degrees too late at the worksheet entry

**Six rows. Certain.**

`K:4237–4242` records `#DIV/0!` for densities whose degree truncates to zero.

The correct priority already exists at `C:423–432`. The catalogue's unconditional `numbers.judged()` prevents that check from running (`D:196–200`).

There is now a direct conflict between two tests:

* `D:688–691,726–739` explicitly assumes `#NUM!` until Excel decides the priority.
* `AR:148–169`, captured from Excel 16.0.20625, gives `#DIV/0!` at zero truncated degrees for both signs of the exceptional x, and `#NUM!` for the CDF or nonzero degrees.

**Repair:** finish reading the arguments and cumulative flag, then let the density perform its existing zero-degree check before rejecting the x value. Preserve the CDF validation order and the earlier propagation of actual errors. Replace the obsolete provisional test expectations with the recorded ones.

### F. GAMMA.DIST at zero and an admitted subnormal scale

**Two rows. Strong evidence.**

`K:702,704` gives `#DIV/0!` for the zero density with shapes 1.5 and 2.

The B23 scale is explicitly constructed as `2^-1025` (`~/codex-runs/cfr2/out/B23-arrays.md:208,250–251`).

The current CDF correctly checks for an admitted subnormal scale before taking the zero endpoint (`G:662–669`). The density checks subnormal scale only inside `x>0`, then returns zero unconditionally for `x=0,alpha>1` (`G:715–720,746–749`).

The earlier 190-case evidence for the endpoint covered scales from `DBL_MIN` upwards. It does not establish the subnormal case (`G:746–748,1857–1875`).

**Likely rule:** at zero, the scale division sees an admitted subnormal divisor before publishing the otherwise zero density. Shapes at or below one may still take their `#NUM!` endpoint check first.

**Repair:** establish that ordering with a small crossed grid. Keep the three scale regions distinct: below `2^-1026`, admitted subnormal, normal. Avoid changing positive-x behaviour, where the measured density error is `#NUM!`.

### G. Negative COTH arguments lose their sign under raised status

**Two rows. High confidence.**

`K:143–144` records `-1` where DNA Calc returns `+1`.

`M:163–168` flushes the argument first and then obtains the special result from that flushed value. `ported/real_policy.rs:8–14` explicitly replaces a subnormal of either sign with positive zero. The source itself describes the negative result as unconfirmed (`M:159–161`).

`FS:1047` currently pins both signs of subnormal to positive one under raised status.

**Likely rule:** choose the sign using the original operand, then apply the divisor's normal-range rule when the reciprocal calculation actually runs.

**Repair:** preserve the original x for `with_zero`, retaining 1 at ordinary zero and the existing compared-sign behaviour. Flush the argument only on the clear-status computation path. Recheck the exact negative subnormal examples before updating `FS:1047`.

### H. Gamma inverse zero probability wins over particular invalid numeric shapes or scales

**Four rows. High confidence for the recorded conditions.**

`K:716–717,729–730` gives zero for both gamma-inverse spellings.

The current order is early numeric rejection at `D:279–285`, then shape validation at `G:943`, then the zero-probability return at `G:953–955`.

The observed rule is that zero probability can decide before the exceptional numeric shape or scale is rejected. It does **not** establish that negative or zero ordinary shapes behave identically.

**Repair:** establish the exact precedence between conversion errors, ordinary domain errors, the zero-probability endpoint and the exceptional numeric value. Implement that decision once in the shared gamma-inverse entry/kernel. Do not move the zero return ahead of all validation indiscriminately.

### I. Remaining argument-reading failures

**29 rows, assigned to the shared-reader lane.**

| Group | Rows | Current early rejection |
|---|---:|---|
| BINOM.DIST and BINOM.DIST.RANGE | 3 | D:316–327 |
| CHIINV and CHISQ.INV.RT | 11 | D:154–160 |
| GAMMA.INV and GAMMAINV, excluding the four zero endpoints | 15 | D:279–285 |

Evidence: `K:100–104,116–131,707–715,723–728`.

These all reach the immediate numeric reader through `nums` (`D:39–45`). The shared-reader report already identifies the same callers (`~/codex-runs/argread1/report.md:277–279`). No distribution-specific numerical repair is indicated for these 29 rows.

---

## 4. Excel questions that distinguish the competing rules

These are **predictions**, including explicit uncertainties. They are intended for a new Excel capture, not as a set of answers to manufacture in the implementation.

For boundary triples, use actual consecutive binary64 inputs delivered through the existing exact-input route. Excel's decimal formula parser can collapse neighbouring values. A triple `x⁻,x,x⁺` below means predecessor, exact value and successor separately. Record the input bits as well as the output bits.

### 4.1 Common setup

| Cell | Formula |
|---|---|
| A1 | `=ROUND(8E+307*2,-308)` |
| A2 | `=ROUND(-8E+307*2,-308)` |
| A3 | `=NA()` |
| A4 | `=1/0` |
| B1 | `=2^-1022` |
| B2 | `=2^-1022*(1+2^-52)-2^-1022` |
| B3 | `=2^-1022*(1+2^-4)-2^-1022` |
| B4 | `=2^-1022*(1+2^-3)-2^-1022` |
| B5 | `=2^-1022*(1+0.8952)-2^-1022` |
| B6 | `=2^-1022*(1+0.8953)-2^-1022` |
| B7 | `=2^-1022*(2-2^-52)-2^-1022` |
| B8 | `=2^-1022-2^-1022*(1+2^-3)` |
| B9 | `=2^-1022-2^-1022*(2-2^-52)` |
| B10 | `=2^-1022*(1+2^-5)-2^-1022` |
| C1 | `=0.5-341109059786196*2^-54` |
| C2 | `=0.5-868946529108146*2^-54` |

C1 and C2 represent the A70 and A57 inputs from `N:69–70`. Confirm their actual stored bits before drawing conclusions. Construct the negative tiny cells by subtraction to separate them from unary-negation behaviour.

This setup extends the existing ERF layouts in `tools/xtask-harness/cell-context/functions-ERF.json:1`, `functions-R3-DIST-ERFSUB.json:1` and the exceptional numeric setup in `AR:1–5`.

### 4.2 ERF and ERFC

| Formula or experiment | Prediction and purpose |
|---|---|
| `=ERF(C1)` | `0x3fe01e565d74c06c`, from K:265. |
| `=ERF.PRECISE(C1)` | Same bits. This establishes whether the discrepancy is shared. |
| `=ERFC(C1)` and `=ERFC.PRECISE(C1)` | Predict `0x3fdfc35345167f28`, the complement of Excel's C1 result. |
| `=ERF(-C1)` | Same magnitude with the sign bit set. |
| `=ERF(0,C1)` | Same bits as `ERF(C1)`. |
| `=ERF(C1,1)` | Stored subtraction of the separately captured endpoint answers. |
| `=ERF(C2)` and `=ERF.PRECISE(C2)` | Predict `0x3fde88e6cad90d29`. This is a control against moving D5 far enough to repair C1. |
| `=ERF(C1-2^-54)` and `=ERF(C1+2^-54)` | Predict values close to `0x3fe01e565d74c06d`. Capture separately to locate the denominator step. |
| `=GAMMA.DIST(C1*C1,0.5,1,TRUE)` | Same answer as ERF.PRECISE if the stored square root reproduces C1. |
| `=CHISQ.DIST(2*C1*C1,1,TRUE)` | Same cross-family check. |
| `=ERF(0.5)` | `0x3fe0a7ef5c18edd2`. |
| `=ERFC(0.5)` | `0x3fdeb02147ce245c`. |
| `=ERFC(1)` | `0x3fc4226162fbddd5`. |
| `=ERFC(4)` | `0x3e508ddd13bd35e6`. |
| `=ERFC(8)` | `0x39ec74fc41217dfd`. |
| `=ERFC(26.54)` and `=ERFC(26.55)` | Predict positive normal followed by zero. Bisect the actual publication transition. |
| `=ERFC(1E300)`, `=ERFC(-1E300)` | 0 and 2. |
| `=ERF(-1E300,1E300)` | 2. |
| `=ERF(1,)` | `#N/A`. |
| `=ERF(TRUE,3)` and `=ERF(FALSE,3)` | `#VALUE!`, confirmed by `tests/captures/fn4_questions/functions-fn4-arguments.capture.json:1646,1659,3638,3651`. |
| `=ERF.PRECISE("0.5")`, `=ERFC("1")` | Predict the corresponding numeric results. |
| `=ERF(NA(),1/0)` | `#N/A`. |

Exact numerical anchors come from `N:127–130`, `S:316–348,417–454`.

Repeat all four spellings at both signs of the neighbour triples around `0.5`, `4`, and the measured ERFC flush point. At 0.5 the two ERF routes can give the same stored number, so the neighbouring inputs carry more information than the join itself.

#### Tiny-argument experiment

| Formula | Prediction |
|---|---|
| `=ERF(B2,B3)` | `#NUM!`, reproducing B20. |
| `=ERF(B2,1)` | `#NUM!` if the first tiny endpoint causes the error independently. |
| `=ERF(0,B3)` | `#NUM!` under the same hypothesis. |
| `=ERF(B2)` | Tentatively `#NUM!`. |
| `=ERF(B1)` | Tentatively `#NUM!` if the B8 observation is a minimum-normal argument. This needs the original layout confirmed. |
| `=ERF.PRECISE(B2)` | Predict zero from the product flush. |
| `=ERF.PRECISE(B5)` and `=ERF.PRECISE(B6)` | Zero, then a positive normal value. |
| `=ERF.PRECISE(B8)` | Predict zero after the product flush. |
| `=ERFC(B2)` and `=ERFC.PRECISE(B2)` | Predict 1. |
| `=ERF(2^-1023)` | Earlier evidence predicts zero. Compare with the identical stored operand constructed by subtraction. |
| `=ERF(2^-540)` and `=ERF(2^-510)` | Predict finite positive numbers if subnormal operands alone cause the error. A failure at the first identifies square underflow as another candidate. |
| `=IFERROR((ERF(B2,B3)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` | Predict 10, as in K:215. |
| `=IF(A1,1,2)*0+IFERROR((ERF(1)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` | 10, because ERF is checked. |
| The same formula with `ERF.PRECISE(1)`, `ERFC(1)` and `ERFC.PRECISE(1)` | 1, because those entries pass formula status. |

The decisive comparison is the **same operand bits**, provided once by direct expression and once by cell reference, with and without prior raised status. It distinguishes a numerical threshold from worksheet evaluation behaviour (`FS:13–38,166–174`, `N:121–137`).

### 4.3 Gamma, chi-square and Poisson

| Formula or experiment | Prediction |
|---|---|
| `=GAMMA.DIST(0,1.5,B4,FALSE)` | `#DIV/0!`. |
| `=GAMMA.DIST(0,2,B3,FALSE)` | `#DIV/0!`. |
| `=GAMMA.DIST(0,2,B10,FALSE)` | `#NUM!` from the shape/scale floor. |
| `=GAMMA.DIST(0,2,B1,FALSE)` | 0. |
| `=GAMMA.DIST(0,1,B4,FALSE)` and `=GAMMA.DIST(0,0.5,B4,FALSE)` | Tentatively `#NUM!`, testing the alternative order of endpoint and scale checks. |
| `=GAMMA.DIST(0,2,B4,TRUE)` | `#DIV/0!`. |
| `=GAMMA.DIST(1,2,B4,FALSE)` | `#NUM!`. |
| `=GAMMA.DIST(B4,2,1,FALSE)` | `#DIV/0!`. |
| `=GAMMA.DIST(B4,2,1,TRUE)` | 0. |
| `=GAMMA.DIST(1.09,B4,1,TRUE)` and `=GAMMA.DIST(1.1,B4,1,TRUE)` | `#DIV/0!`, then 1, from the fractional-shape branch change. |
| `=GAMMA.DIST(3*2^1022,3,1,TRUE)` | 1. The next larger stored x should give `#NUM!`. |
| `=CHISQ.DIST(0,1,FALSE)`, `=CHISQ.DIST(0,2,FALSE)`, `=CHISQ.DIST(0,3,FALSE)` | `#NUM!`, 0.5, 0. |
| `=CHISQ.DIST(0,10000000000.5,TRUE)` | 0 if truncation precedes the ceiling. |
| `=CHISQ.DIST(0,10000000001,TRUE)` | `#NUM!`. |
| `=CHISQ.DIST(2,3.99,TRUE)` | Same bits as `=GAMMA.DIST(2,1.5,2,TRUE)`. |
| `=CHISQ.INV(0,2)`, `=CHISQ.INV(1,2)` | 0, `#NUM!`. |
| `=CHISQ.INV(0.5,10000000001)` | `#NUM!`. |
| `=CHIINV(1,3)`, `=CHISQ.INV.RT(0,3)` | 0, `#NUM!`. |
| `=CHIINV(1E-20,1)` | `#NUM!` because the stored complement is 1. |
| `=CHIINV(1E-20,2)` | Finite, approximately 92.1034037197618. |
| `=CHIINV(0.625,2)` and adjacent probabilities | Exponential right inverse. Equality takes the ordinary logarithm route, the successor takes `log1p`. |
| `=CHISQ.INV.RT(0.9999,4)` | `0x3f9d19bb9717c1b8`. |
| `=CHISQ.INV.RT(0.9999+2^-53,4)` | `0x3f9d19bb9717bc64`. |
| `=GAMMA.INV(0.9999+2^-53,2.5,1)` | `0x4029bead4ea92c1f`. |
| `=GAMMA.INV(0.5,B4,1)` | `#DIV/0!`. |
| `=GAMMA.INV(0,A1,1)` and `=GAMMAINV(0,2,A1)` | 0. |
| `=GAMMA.INV(0,-1,1)`, `=GAMMA.INV(0,2,0)` | Tentatively `#NUM!`. These separate ordinary invalid shapes from the exceptional numeric case. |
| `=GAMMAINV(0,NA(),1)` | `#N/A`. |
| `=GAMMA.INV(0.5,1,2)` | Approximately 1.38629436111989, with the stored scale applied after the logarithm. |
| `=POISSON.DIST(-0.1,2,TRUE)` | `#NUM!`. |
| `=POISSON(0.5,-1,FALSE)` | `2.718281828459045`. |
| `=POISSON.DIST(0,-710,TRUE)` | `#NUM!`. |
| `=POISSON.DIST(0,710,FALSE)` | A nonzero subnormal exponential. |
| `=POISSON.DIST(1,0,TRUE)` and `=POISSON(1,0,FALSE)` | 1 and 0. |
| `=POISSON.DIST(2.99,3,TRUE)` | Same bits as count 2, `0.4231900811268434`. |
| `=POISSON.DIST(2,3,FALSE)` | `0.22404180765538775`. |
| `=POISSON.DIST(1,2,FALSE)` | `0.27067056647322535`. |

References: `G:641–749,938–984,1857–1907,1916–1944,2438–2472`, `C:31–65,86–157,1248–1300`, `P:613–646`, `K:4126–4148`.

#### Numerical branch separators

Run these with neighbouring stored doubles around the varying value. The predictions specify the algorithm as well as the expected relationship.

| Formula, varying x or a | Prediction |
|---|---|
| `=GAMMA.DIST(x,0.75,1,TRUE)` at `x=0.5` and `1.1` | Small-shape alternating series at 0.5, upper fraction at 1.1. |
| `=GAMMA.DIST(0.625,a,1,TRUE)` at `a=0.875` | The `a-x≤0.25` series decision includes equality. |
| `=GAMMA.DIST(x,2.5,1,TRUE)` at `x=2.5,30` | Series at 2.5, half-integral sum through 30, then upper fraction. |
| `=GAMMA.DIST(21,a,1,TRUE)` at `a=20` | Integer finite sum at equality, central Temme expansion at its successor. |
| `=GAMMA.DIST(x,40,1,TRUE)` at `x=28,40,52` | Noncentral at the two exact ratio boundaries, central at 40. |
| `=GAMMA.DIST(4.438564...,a,1,FALSE)` using x bits `4011c116f0d0c789`, a bits `3ff199999999999a/b` | `0x3f8d844ea734fe8c` then `0x3f8d844ea734fe95`. Use the exact bits, as pinned at P:1373–1374. |
| `=POISSON.DIST(100,x,FALSE)` at `x=100/1.5` and `150` | The deviance series includes stored `abs(v)=0.2`. Capture the neighbouring means to distinguish a quotient test from cross-multiplication. |
| `=POISSON.DIST(19,x,TRUE)` for `x=20,30` | Compare directly to `=CHISQ.DIST.RT(2*x,40)` using the identical stored x. |
| `=GAMMA.INV(x,0.5,1)` at `x=SQRT(0.5),0.85,15/16` | Four inverse-ERF regions. At the last join the recorded exact triple is `3ffbc216c7699397`, `3ffbc216c76993a9`, `3ffbc216c76993b4`. |
| `=GAMMA.INV(x,2,1)` near `x=EXP(-4/1.24)` | AS 91 power seed below the crossover and Goldstein above. The strict test is on the stored logarithmic product. |

Sources: `B:266–415`, `G:775–835,1883–1903`, `P:1360–1380`, `X:666–693`.

For the massive-shape gamma inverse, use the already recorded inputs at `G:992–1010,1391–1492` and `W:1732–1759,1981–2006`. I would not submit fresh huge gamma shapes through the ordinary answer service. The repository explicitly records that risk (`G:615–616`, `LB:581–586`).

### 4.4 Beta and F

| Formula or experiment | Prediction |
|---|---|
| `=BETADIST(0,2,3)` and `=BETADIST(1,2,3)` | 0 and 1. |
| `=BETADIST(2,2,3,2,4)` | 0 before width division. |
| `=BETADIST(0.5,2,3,1,1)` | `#NUM!`. |
| `=BETADIST(0.5,4,4)` | `0.5+2^-53`, distinguishing the complement used by BINOM.DIST. |
| `=BETADIST(0.5,2^-104,2^-104)` | `0x3fe000000000000e`. At both predecessor shapes predict exactly 0.5. |
| `=BETADIST(0.5,B3,B3)` | `#DIV/0!`, from the subnormal shape sum. |
| `=BETADIST(0.5,B10,1)` | `#NUM!`. |
| `=BETADIST(0.5,B3,1)` | 1 at the admitted shape floor. |
| `=BETADIST(B4,0.5,2)` | 0 after the worksheet coordinate flush. |
| `=BETA.INV(0,2,3)` and `=BETA.INV(1,2,3)` | Both `#NUM!`. |
| `=BETA.INV(0.5,1,1,-2,2)` | 0. |
| `=BETA.INV(0.5,20,B3)` | 0.5, as pinned at G:2481. |
| `=BETA.INV(0.5,B3,20)` | `#NUM!`, as pinned at G:2485. |
| `=BETA.INV(1E-100,1,2)` and the version with upper bound `2^100` | Predict the same stored unit root before scaling. |
| `=F.DIST(0,1,5,FALSE)`, `=F.DIST(0,2,5,FALSE)`, `=F.DIST(0,3,5,FALSE)` | `#NUM!`, 1, 0. |
| `=F.DIST(1,1,1,TRUE)` | Predict `0x3fe0000000000001`, with the complementary right tail `0x3fdffffffffffffe`. |
| `=F.DIST(B1,2,1,TRUE)` | `0x0010000000000000`. |
| `=F.DIST(B1,2,2,TRUE)` | `0x001000000000007c`. |
| `=F.DIST(B1,2,3,TRUE)` | 0. |
| `=F.DIST(B1,2,10,TRUE)` | `#NUM!`. |
| `=F.DIST(B4,2,3,FALSE)` | `#DIV/0!`. |
| `=F.DIST(1E308,2,3,TRUE)` and density version | `#DIV/0!` and `#NUM!` respectively, from the overflowing stored degree product. |
| `=F.INV(0,2,3)` and `=F.INV(1,2,3)` | 0 and `#NUM!`. |
| `=F.INV(B1,2,100)` | 0. |
| `=F.INV(2^-1022*(1+2^-32),2,100)` | `0x00100000000fffdc`, exposing the unflushed beta root. |

Sources: `G:66–125,467–515,2438–2488`, `C:159–333,355–402,1809–1819,1939–1954`, `P:426–436`, `W:157–180,937–950`.

Additional finite, inexpensive branch probes:

| Formula | Predicted decision |
|---|---|
| `=BETADIST(x,0.5,0.5)` around `x=0.9` | Direct arcsine below, reflected arcsine at and above. |
| `=BETADIST(x,1,3)` around `0.1` | Direct small-tail calculation below, complementary power from equality. |
| `=BETADIST(x,3,1)` around `0.9` | Power through equality, `expm1` above. |
| `=BETADIST(x,0.3,16)` around `0.1,0.3,0.5` | Changes in small-shape series, gamma expansion and reflection. |
| `=BETADIST(0.8,a,0.5)` around `a=15` | Shifted gamma expansion through 15, direct above it. |
| `=BETADIST(x,12.5,2)` around `x=0.35` | Power series through `b*x=0.7`, then recurrence. |
| `=BETADIST(0.25,20,b)` around `b=40` | Recurrence below 40, continued fraction at 40. |
| `=BETADIST(0.5,a,a)` at `a=9999,10000,10001` | Central asymptotic branch only above 10000. |
| `=BETADIST(x,20,0.5)` around `0.99` | Separate the logarithm and density reflection thresholds. |
| `=F.DIST(x,4,8,TRUE)` and density version around `x=2` | Equality belongs to the lower-ratio orientation. |
| `=F.INV(x,3,7)` around `0.5` | Direct beta coordinate through equality, reflected thereafter. |

Sources: `B:1040–1051,1139–1145,1249–1365,1403–1484`, `C:189–210,264–304,359–378`.

For the inverse's extreme iteration and overflow cases, replay the captured boundaries at `G:1190–1222,1250–1336,2611–2631`, together with the existing `functions-dist-r10-bthird.json` and `functions-dist-r10-bover.json` question sets. Avoid starting a new large sweep of pathological small-shape or huge-shape inverses. `LB:653–660` records the resulting timeout problem.

### 4.5 Student t

| Formula | Prediction |
|---|---|
| `=T.DIST(A1,0,FALSE)` | `#DIV/0!`. |
| `=T.DIST(A2,-0.5,FALSE)` | `#DIV/0!`. |
| `=T.DIST(A1,0.999,FALSE)` | `#DIV/0!`. |
| `=T.DIST(A1,0,TRUE)` | `#NUM!`. |
| `=T.DIST(A1,0,NA())` | `#N/A`. |
| `=T.DIST(1,-1,FALSE)` | `#DIV/0!` from `v+x²=0`. |
| `=T.DIST(1,-2,FALSE)` | `#NUM!`. |
| `=T.DIST(1E300,0,FALSE)` | `#DIV/0!` before squaring x. |
| `=T.DIST(1E300,2,FALSE)` | `#NUM!`. |
| `=T.DIST(0,10000000001,FALSE)` | Finite density near `1/sqrt(2π)`. The cumulative version is `#NUM!`. |
| `=T.DIST(1,1,FALSE)` | Stored reciprocal of `2*PI()`. |
| `=T.DIST(2,2,FALSE)` | Same bits as `=POWER(6,-1.5)`. |
| `=T.DIST(3,9,FALSE)` with adjacent x | Equality takes the logarithmic exponent. The predecessor tests the deviance exponent. |
| `=T.DIST(2^-30,1,TRUE)` | 0.5 if the stored beta coordinate rounds to 1. |
| `=T.DIST(-2^511,1,TRUE)` with adjacent magnitudes | Positive tiny lower tail at the normal-coordinate boundary, zero once the stored beta coordinate is subnormal. |
| `=T.INV.2T(0,1)`, `=TINV(0,2)` | `#DIV/0!`, `#NUM!`. |
| `=TINV(0.5,1)` | Exactly 1. |
| `=T.INV.2T(1,5)` | 0. |
| `=T.INV.2T(1.5,1)` | Exactly -1. |
| `=TINV(2,5)` and `=TINV(-0.1,5)` | `#NUM!`. |
| `=TINV(B1,1)` and `=TINV(B1,2)` | `#DIV/0!`, `#NUM!` after halving. |
| `=T.INV.2T(2^-1021-2^-1074,1)` | `0x7fb45f306dc9c883` when the actual stored input is `0x001fffffffffffff`. |
| `=T.INV.2T(1E-300,10)` | `0x464158966e99f7b0`. |
| `=TINV(x,7)` around `0.9,1,1.1` | Direct and complementary coordinates switch at the two reflected 0.9 boundaries, with exact zero at 1. |

Evidence: `AR:148–169`, `C:423–506,511–547,614–672,969–1018,1749–1765`, `W:882–901`.

### 4.6 Binomial and hypergeometric

| Formula | Prediction |
|---|---|
| `=BINOM.DIST(-0.1,5,0.5,FALSE)` | `#NUM!`. |
| `=BINOM.DIST(2.9,5.9,0.5,FALSE)` | Same bits as `(2,5,0.5,FALSE)`. |
| `=BINOM.DIST(0,0,1,FALSE)` | 1. |
| `=BINOM.DIST(0,5,1,FALSE)` | `#NUM!`. |
| `=BINOM.DIST(0,5,1,TRUE)` | 0. |
| `=BINOM.DIST.RANGE(5,1,0)` | 0. |
| `=BINOM.DIST(3,7,0.5,TRUE)` | `0x3fdffffffffffffe`. |
| `=BINOM.DIST(9,10,0.99,TRUE)` | Predict the complement from `I_p(10,1)`, distinguishable from `BETADIST(1-0.99,1,10)`. |
| `=BINOM.DIST(0,2147483646,0,FALSE)` | 1, without a long calculation. |
| `=BINOM.DIST(0,2147483647,0,FALSE)` | `#NUM!`. |
| `=BINOM.DIST.RANGE(5,0.5,3,2)` | `#NUM!`. |
| `=BINOM.DIST.RANGE(3,2^-54+2^-65,1,2)` | 0 at the last stored complement equal to 1. |
| Same formula with p bits `0x3c90020000000001` | `0x3cb7ffffffffffff`. |
| `=BINOM.DIST.RANGE(100,0.3,36,38)` | `0x3fb5047ada4d1cb0`. |
| `=BINOM.DIST.RANGE(100,0.3,37,39)` | `0x3fae2705b374d722`, across the 0.9 tail switch. |
| `=BINOM.DIST.RANGE(2410,0.25,2,3)` | 0. |
| `=BINOM.DIST.RANGE(2410,0.25,3)` | Approximately `6.8E-294`. |
| `=BINOM.DIST.RANGE(2410,0.25,1,3)` | Approximately `6.84E-294`, from recovered mass summation. |
| `=HYPGEOM.DIST(-0.1,2,2,5,FALSE)` | `#NUM!`. |
| `=HYPGEOM.DIST(0,0,0,0,FALSE)` | Tentatively 1. Test the degenerate population separately. |
| `=HYPGEOM.DIST(0,1,0,2,TRUE)` | `0.9999999999999999`. |
| `=HYPGEOM.DIST(1,1,0,2,TRUE)` | 1. |
| `=HYPGEOM.DIST(0,4,4,5,FALSE)` | 0, below feasible support. |
| `=HYPGEOM.DIST(60,200,300,1000,TRUE)` | `0x3fe12fd02ab09627`. |
| `=HYPGEOM.DIST(61,200,300,1000,TRUE)` | `0x3fe3587a7a73140a`, testing the reflected seed. |
| `=HYPGEOM.DIST(1223,2446,2446,4892,FALSE)` | `0x3f975bfc6f4d358e`. |
| `=HYPGEOM.DIST(1224,2448,2448,4896,FALSE)` | `0x3f97598b24011404`, after denominator fallback. |
| `=HYPGEOM.DIST(0,1,0,2147483647,FALSE)` | `#NUM!` from the count ceiling. |

Sources: `P:378–437,440–566,653–758,1157–1186,1725–1786`, `W:953–1038`.

Also replay the lower-tail and upper-tail subnormal transitions with the exact probabilities at `W:957–965` and `P:1278–1285`. They distinguish the result of an endpoint mass from its use as a subtraction operand.

### 4.7 TANH and COTH

| Formula | Prediction |
|---|---|
| `=TANH(0)` | 0. |
| `=COTH(0)` | `#DIV/0!`. |
| `=TANH(0.5)` | `0x3fdd9353d7568af4`. |
| `=TANH(1)` | `0x3fe85efab514f394`. |
| `=COTH(B1)` | `0x7fd0000000000000`. |
| `=COTH(B4)` and `=COTH(B8)` | Both `#DIV/0!`. |
| `=TANH(B4)` and `=TANH(B8)` | Both positive zero. |
| `=IF(A1,1,2)*0+COTH(B4)` | 1. |
| `=IF(A1,1,2)*0+COTH(B8)` | -1. |
| `=IF(A1,1,2)*0+COTH(B9)` | -1. |
| `=IF(A1,1,2)*0+COTH(0)` | 1. |
| `=IF(A1,1,2)*0+TANH(B8)` | -1, testing whether TANH also uses the original sign. |
| `=IF(A1,1,2)*0+COTH(-0.5)+COTH(-0.5)` | First contribution -1, second the ordinary negative reciprocal. The status should have been consumed. |
| `=TANH(710)`, `=COTH(710)` | Both 1. |
| `=TANH(-1E300)`, `=COTH(-1E300)` | Both -1. |
| `=TANH("1")`, `=COTH(TRUE)` | Same answers as their numeric-one calls. |
| `=TANH(NA())`, `=COTH("abc")` | `#N/A`, `#VALUE!`. |

Sources: `M:156–171,204–212`, `FS:325–345,1009–1093`, `ported/tanh.rs:21–26`, `tests/witnesses/COTH.json:12`.

Repeat both signs at predecessor/exact/successor inputs around `2^-52`, `1`, and at `18,18.5,18.7,19,19.1,20,709,710`. For each ordinary finite x, capture `TANH(x)`, `COTH(x)`, `1/TANH(x)` and `SINH(x)/COSH(x)` where the component calls remain finite.

The prediction is that COTH matches the x87 reciprocal of the stored TANH composition. Below 1, the public SINH/COSH quotient may differ because the internal denominator uses the `expm1` pair. This is the best direct test of the competing descriptions (`ported/tanh.rs:3–13`, `FS:320–322`).

### 4.8 Formula-status and type/error controls across families

Use the same existing status diagnostic as the repository (`FS:179–199,489–493`):

```excel
=IF($A$1,1,2)*0+IFERROR((POISSON.DIST(2,3,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1)
```

Substitute each call below for the POISSON.DIST call. A result of 1 means the status passed through the successful function. A result of 0 means it cleared the status. A result of 10 means the function encountered an error and the status was consumed. An ordinary function error with the status retained produces 11.

| Substituted call | Prediction |
|---|---:|
| `POISSON.DIST(2,3,TRUE)` | 1 |
| `POISSON(-1,3,TRUE)` | 11 |
| `GAMMA.DIST(1,2,3,TRUE)` | 1 |
| `CHISQ.DIST(1,2,TRUE)` | 1, unconfirmed |
| `CHISQ.INV(0.5,2)` | 1, unconfirmed |
| `F.INV(0.5,2,4)` | 1, unconfirmed |
| `HYPGEOM.DIST(1,2,3,6,TRUE)` | 1, unconfirmed |
| `BINOM.DIST(2,5,0.5,TRUE)` | 1, unconfirmed |
| `ERF(1)` | 10 |
| `ERF.PRECISE(1)` | 1 |
| `COTH(-0.5)` | 0 |
| `TANH(-0.5)` | 0 |

Independently test `=POISSON.DIST(1,2,A1)*0+IFERROR(ROUND(5,0)*0,1)` and its POISSON counterpart. I predict 1 if logical conversion raises status as suspected in `K:4143`. Repeat with numeric zero and `FALSE`, predicted 0.

For type coverage, use the following common controls once per distinct kernel signature, including each alias:

* Numeric text in a numeric slot should give the corresponding numeric calculation.
* `"TRUE"` and `"FALSE"` in a cumulative slot should select the matching branch. `"1"` and `"bad"` should give `#VALUE!`.
* A supplied `NA()` or `1/0` should propagate in reading order before ordinary arithmetic.
* A blank reference used as a number should behave as zero, subject to the function's domain.
* Test literal logicals and reference-held logicals separately for ERF and ERFC.
* Repeat representative calls with a two-element array containing one valid number and one error, confirming the individual worksheet results.

These controls follow `coerce.rs:166–182,215–251`, `D:370–396` and the existing error fixtures `AR:134–169,3527–3670,3799–3806`. The other lane owns changes to the general conversion logic.

---

## 5. Recommended repair order

### Step 1 — Resolve test contradictions and status classifications

Update the T.DIST zero-degree tests against the captured Excel answers. Confirm and add the missing formula-status entries. Restore the original sign in raised-status COTH.

These changes are independently testable through the real worksheet call route. They have no dependency on a new numerical approximation.

**Evidence:** `D:688–740`, `AR:148–169`, `FS:369–389,565–625,1047`, `K:142–144,703,4126–4148`.

### Step 2 — Repair gamma endpoint ordering

Capture the zero-x density grid crossing the admitted subnormal-scale band. Separately establish the inverse's zero-probability precedence and synchronize it with the reader lane.

Keep the positive-x density, ordinary-scale endpoint and Halley arithmetic unchanged.

**Evidence:** `G:641–749,938–968,1857–1875`, `K:702–704,716–717,729–730`.

### Step 3 — Establish ERF's tiny-operand exception

Reproduce the 22 error rows with layouts that retain exact operand bits. Compare direct expressions, cell references, single and double endpoints, and the four spellings. Determine whether the missing condition belongs to ToolPak status handling or the numerical kernel.

Land that independently of any change to the rational coefficients.

**Evidence:** `K:214–235`, `D:370–396`, `FS:565–575,614–624`, `N:121–140`.

### Step 4 — Replace the low ERF coefficient derivation

Freeze the 70 targeted arguments and new neighbouring windows. Recover the stage boundaries and coefficient constraints. Require a new derivation to predict fresh, independently chosen arguments.

Retain the upper ERFC tables initially. Check all consumers of the revised low rational, particularly half-shape gamma, one-degree chi-square, Temme, beta gamma expansions and beta asymptotics.

**Evidence:** `N:29–140,398–468`, `B:127–136,608–625,1155–1164`, `X:486–505`.

### Step 5 — Validate the two upper ERFC tables independently

Reconstruct their generating approximations and establish which coefficient bits are actually observable. Preserve any table that passes independent discriminating inputs until a more strongly derived replacement exists.

Do not interpret the low ERF failure as proof that either upper table fails.

**Evidence:** `N:197–251,483–524`, `S:417–488`.

### Step 6 — Consolidate shared gamma and beta numerical decisions

Handle each item in its own change:

1. Gamma inverse initialization and huge-shape failures.
2. Beta inverse correction-overflow and thirding rules.
3. Beta gamma-expansion underflow, seed retention and log-domain rescaling.
4. Remaining Poisson/deviance and central-expansion last-bit differences, if fresh comparisons reproduce them.

Retain the existing exact arithmetic order while addressing each issue. Avoid simultaneous changes to the forward ratio, density and inverse solver.

**Evidence:** `G:410–429,593–629,764–935`, `B:1194–1200,1444–1484`, `X:1525–1561,1796–1876`, `W:2102–2136`.

### Step 7 — Complete discrete and wrapper verification

Verify range endpoint operands, hypergeometric support and mean comparisons, F and t reflection joins, and COTH/TANH interior and saturation boundaries.

The existing exact witnesses provide a good starting point. Some tests still accept relative error, including the older F density test at `C:1203–1221`. Supplement these with exact-bit assertions from fresh Excel captures.

Use the existing `invoke`-based witness route and cell-context system. Do not introduce a second numerical evaluator or comparison path (`crates/calc-func/CONTRACT.md:5–13`, `W:882–901,1118–1193`).

For every numerical change, freeze the proposed rule first, then measure untouched Excel inputs. The repository's landing rule requires fresh evidence and reporting any lost rows (`AGENTS.md:20–26`, `LB:18–28`).

---

## 6. Function-by-function verdict

The special-casing column assesses each function's own numerical decisions and directly defining approximations. A shared ERF dependency is identified in the reason where relevant. Otherwise it would misleadingly give nearly every distribution the same verdict.

| function | verdict | one-line reason | special-casing |
|---|---|---|---|
| ERF | replace | Disproved low rational and 22 unresolved tiny-argument errors. N:29–81, K:214–265 | clear |
| ERF.PRECISE | replace | Shares the disproved low rational. Keep its distinct worksheet entry. S:27–32 | clear |
| ERFC | rework | Inherits low rational errors and has searched upper-table bits requiring independent derivation. N:143–230 | clear |
| ERFC.PRECISE | rework | Direct alias of the same numerical kernel. S:69–71 | clear |
| CHISQ.DIST | check | Gamma identity is supported. Verify missing formula-status classification and inherited ERF behaviour. C:31–65 | none |
| CHISQ.INV | check | Correct shared gamma route, with missing formula-status coverage. C:86–96 | none |
| CHISQ.INV.RT | check | Preserve direct upper-tail inversion. Review duplicated huge-shape initialization. C:98–157 | doubtful |
| CHIINV | check | Same right-tail solver and initialization concern. D:158–161 | doubtful |
| GAMMA.DIST | rework | Zero-density scale precedence and missing formula-status classification. G:662–749 | none |
| GAMMA.INV | rework | Zero-probability precedence and detached huge-shape setup. G:593–629,938–968 | doubtful |
| GAMMAINV | rework | Same endpoint and initialization issues. D:283–286 | doubtful |
| POISSON.DIST | rework | Missing formula-status classification and one logical/status interaction. K:4139–4148 | none |
| POISSON | rework | Same status failure. Keep the measured zero-count rule. P:613–646 | none |
| F.DIST | check | Strong density evidence. Recheck beta orientation and inherited error-function approximations. C:159–333 | none |
| F.INV | check | Unflushed beta-root route is supported. Missing formula-status coverage. C:355–402 | none |
| BETA.INV | check | Strong AS 109 evidence, with a questionable overflow-dependent thirding condition. G:410–429 | doubtful |
| BETADIST | check | Algorithm 708 is appropriate. Consolidate and verify the scattered tiny-tail decisions. B:1194–1197,1444–1484 | doubtful |
| T.DIST | rework | The worksheet entry prevents the proven zero-degree density error from winning. D:196–200, AR:148–169 | none |
| T.INV.2T | check | Preserve probability halving, reflection and Cauchy reciprocal. Verify both beta-coordinate joins. C:614–672 | none |
| TINV | check | Same implementation and unusual but supported domain. D:224–227 | none |
| HYPGEOM.DIST | check | Strong mass and tail evidence. Check missing formula-status coverage and large-count comparisons. P:649–758 | none |
| BINOM.DIST | check | Supported Loader and beta algorithms. Verify missing formula-status coverage. P:378–437 | none |
| BINOM.DIST.RANGE | check | Several asymmetric tail and subnormal rules have direct evidence but need one coherent explanation. P:440–566 | doubtful |
| COTH | rework | Provisional preflush destroys the negative sign under raised status. M:156–171 | clear |
| TANH | tidy | The measured `expm1`/EXP composition is sound. Clarify the status explanation and extend join tests. `ported/tanh.rs:3–26` | none |

**Bottom line:** The next agent can repair most recorded functional errors without replacing the distribution mathematics. The main unresolved numerical research is the low ERF coefficient construction. The highest-value remaining Excel experiment is the tiny-argument ERF comparison across identical input bits, calculation contexts and worksheet spellings. It will determine whether the 22 functional errors belong in the ERF entry or in shared arithmetic handling.