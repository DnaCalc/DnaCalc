# DNA Calc worksheet-function review

**Revision reviewed:** `9b01dcf2f`  
**Scope:** 33 worksheet functions, including all seven CUBE functions and all four ETS functions.  
**Method:** Read-only source, test and recorded-answer review. I did not change files, build the workspace, run its tests or ask Excel new questions. I used in-memory arithmetic to investigate several last-bit differences.

## 1. Findings that should determine the repair

The largest remaining numerical problem is **automatic ETS season detection**. Its implementation contains decisions specific to periods 3, 4, 5, 6, 9 and 11, including combinations of particular periods and numbers of completed cycles. The recorded failures show that these decisions do not generalize.

The most promising independent repairs are considerably smaller.

| Priority | Finding | Confidence |
|---|---|---|
| 1 | RATE, VDB and XIRR refuse calls under a raised formula floating-point status before their numerical kernels run. | High |
| 2 | CUBEMEMBER, CUBESET and CUBEVALUE unpack a one-element error array before checking the connection. | High |
| 3 | LOGEST and GROWTH lose the position of the first invalid observation. | High |
| 4 | GEOMEAN returns equal inputs before checking whether their significand product overflows. | High |
| 5 | An unordered ETS timestamp inside an otherwise regular timeline belongs with the following observation in five independently replayed recorded misses. | High for those histories |
| 6 | The last ETS forecast interval loses a bit by subtracting two rounded forecasts. Four distinct misses support changing the arithmetic. | High for the location, medium for the replacement |
| 7 | The six complex functions' ordinary recorded misses share a missing date-text interpretation context. | High |
| 8 | INFO needs application-session facts that the current host does not supply. | High |
| 9 | AMORDEGRC has a region where identical formulas have produced different recorded Excel results. | High that the evidence is inconsistent |

The financial root solvers and the regression QR implementation already have substantial evidence behind them. Replacing those algorithms wholesale would put many established answers at risk.

### Evidence and notation

I use these source abbreviations throughout. Numbers following a filename are source line numbers.

| Abbreviation | Path |
|---|---|
| `C/` | `crates/calc-func/src/catalogue/` |
| `P/` | `crates/calc-func/src/ported/` |
| `S/` | `crates/calc-func/src/` |
| `T/` | `crates/calc-func/tests/` |
| `A` | `crates/calc-catalogue/src/ported.rs` |
| `E` | `C/statistics/ets.rs` |
| `R` | `P/regression_forecast_family.rs` |
| `B` | `P/bond_core_family.rs` |
| `X` | `P/complex_family.rs` |
| `K` | `~/codex-runs/sweep280/known.md` |
| `L` | `~/codex-runs/sweep280/LIST.md` |
| `D/name` | `tools/xtask-harness/cell-context/functions-name.json`, line 1 |
| `Earlier/name` | `~/codex-runs/cfr2/out/name.md` |

In numerical descriptions, **store** means rounding an intermediate to its stored binary64 representation. Where the code uses the x87 helpers, the operation first has extended-precision arithmetic. **FTZ** means that a result below the normal range becomes zero at the specified operation.

I treated earlier readings as leads. The evidence for conclusions below is the current source, executable test assertions, recorded answers, or explicitly identified arithmetic reconstruction.

The inventories disagree in places. For example, `K:29-65` contains 36 AMORDEGRC rows against two in `L:130`, and `K:314-692` contains 378 SEASONALITY rows against 53 in `L:244`. The counts below describe recorded rows, including repeats. They are not a newly measured failure count for this checkout.

The proposed Excel questions are predictions, not new observations. The repair agent should freeze them before asking Excel and reserve independent questions for validation, following `docs/research/last-bit-guide.md:18-36,688-697,735-747` and `docs/research/fuzz-playbook.md:261-286`.

---

## 2. Financial functions

### RATE

**Current calculation.** `P/financial_time_value_family.rs:15-34,81-108,347-429,441-482,518-665`.

RATE uses a secant search in the rate itself. The objective is the stored FV balance. For nonzero rates it computes the growth factor, stores `(growth-1)/rate`, applies payment timing, combines the present-value and payment terms, then includes future value. The zero-rate path uses the linear annuity balance.

The second search point is the guess changed by `0.001` against the balance's sign. A flat balance gets one nudge in the direction of travel. Each step stores the numerator and quotient separately. Convergence requires both the step and residual to be at most `1E-7`. There are 200 steps, with a separate final `1E-4` acceptance check. The returned root must satisfy the lower bound on `1+rate`.

**Special-casing audit.**

- The `0.001`, 200, `1E-7` and `1E-4` constants have independent boundary evidence. Keep them. `P/financial_time_value_family.rs:415-428,520-530,623-660`.
- The negative-period asymptotic acceptance rule and the restart at `current+0.001` deserve preservation tests. They describe unusual behavior, but the source records multi-row discrimination against other rules. `:483-516,568-603`.
- The large-rate thresholds at `:400-403` only classify traces. They do not select answers.

**Known wrong answers.** All ten rows in `K:4196-4205` are refusals, including calls whose expected result is a normal number, an error, or a later floating-point-status effect. The common fault is the missing formula-status classification discussed below. I found no evidence in these rows that the secant solver needs replacement.

**Numerical evidence.** Different guesses legitimately produce different final bits. `T/witnesses/RATE.json:10-11` records `RATE(10,-120,1000,0,0,0)` and the same call with guess `.02` as `3fa1b74af42c3c50` and `3fa1b74af42c3d0e`. This is consistent with stopping a finite secant iteration. A more accurate mathematical root would change both.

### XIRR

**Current calculation.** `P/cashflow_rate_family.rs:94-103,123-143,662-787`.

The first cash flow is the date anchor. Later flows are discounted in input order by `(1+r)^((date-date0)/365)` and the anchor is added last. The solver uses the undiscounted sum of later flows to decide whether to reverse a positive guess. Zero guess becomes `1E-5`.

Positive searches double an endpoint until bracketed. Negative searches select a bracket adjoining zero or −1. Bisection computes `upper - 0.5*(upper-lower)`. The initial endpoint and bisections share 100 evaluations.

The stopping conditions are width at most `1E-8*(1+2*ABS(midpoint))`, and, for a nonpositive midpoint, residual at most `2E-8*ABS(first_flow)`.

**Special-casing audit.** The asymmetric residual comparison, zero-guess substitution, sign reversal and shared budget all look unusual. They are supported by probes separating them from plausible alternatives, particularly `P/cashflow_rate_family.rs:762-776` and `T/f3_financial.rs:6020-6079`. I would leave these intact.

**Known wrong answers.**

- `K:4581` is the same formula-status refusal as RATE.
- `K:4580` expects `#NUM!` ahead of an erroneous date. `C/financial.rs:657-679` tests `guess <= -1` before traversing pairs but permits the stored exceptional value to reach the kernel. The value of `A7` needs reconstruction before assigning a more specific cause. This is a domain-order question at the kernel boundary.

Do not replace XIRR with Newton iteration or an analytic two-payment solution. The recorded near-zero answers and limits on evaluations exclude those as general replacements.

### YIELD

**Current calculation.** `B:560-621,624-693,701-732,746-874`.

The kernel establishes the coupon schedule, day-count basis and fractional first coupon period.

With one coupon remaining it computes, in stored stages,

```
dirty = price/100 + (accrued_days/period_days)*(rate/frequency)
gain  = redemption/100 + rate/frequency - dirty
yield = (gain/dirty) * ((frequency*period_days)/days_to_maturity)
```

With several coupons it starts from a price-and-years approximation. Writing `d=price-100`, the seed is approximately

```
((years*rate)*100 - d) /
((years*100 + (d*years)/2) + d/4)
```

It then sums discounted coupons in increasing coupon order, adds discounted redemption, computes the price derivative separately, and applies Newton corrections to the clean-price residual.

**Special-casing audit.**

- Negative discount bases are allowed for integral coupon exponents. This is supported by the negative-base answers in `T/f3_financial.rs:3208-3239`.
- `ABS(step)<=1E-10` returns the pre-update iterate. Convergence on evaluation 100 produces `#NUM!`, whereas exhausting 100 corrections can publish the last iterate. The distinction is surprising but consistent with a post-decrement loop counter. `B:834-874,2401-2466`.
- An infinite correction returns the last finite iterate. Redemption derivative overflow is checked after convergence. These deserve holdouts, especially where the derivative underflows. `B:803-861`.
- The one-coupon quotient rules at `B:714-732` have direct tiny-price evidence. They are not arbitrary price thresholds.

**Known wrong answers.** `K:4584-4585` both encounter an exceptional rate or price before the full bond calculation. `C/bonds.rs:215-221` obtains ordinary required numbers before invoking the kernel. The first recorded answer establishes that a later invalid price can win. The second establishes that a valid one-period calculation can return zero. Once the shared reader work is available, check the one-coupon quotient path before changing Newton.

### ACCRINT

**Current calculation.** `C/bonds.rs:253-281`, `B:1137-1200,1214-1319,1329-1364`.

The first coupon anchors a backwards coupon schedule with month-end handling. The coupon amount is `par*(rate/frequency)` with stored multiplication. The two calculation methods divide the issue-to-settlement interval into different partial and full coupon periods. The true method can walk backwards through periods before the first coupon or sum overlapping periods after it. The final factor multiplies the coupon amount.

The method argument has its own precedence. Text, including `"1"`, produces `#VALUE!`, and every nonzero numeric method means true.

**Special-casing audit.** The method-specific schedule and the different day-count bases are substantive rules. I found no formula-specific exception worth removing. Preserve the February, month-end and serial-60 tests in `T/f3_financial.rs:647-875`.

**Known wrong answers.** All ten rows in `K:18-27` concern the admission of the exceptional rate or par. Some require a later error to win, others require zero. The relevant early boundary is `C/bonds.rs:268-274`, followed by the arithmetic at `B:1195-1200`. There is no evidence in these rows for changing coupon segmentation.

### DB

**Current calculation.** `P/depreciation_family.rs:39-45,89-164,166-245`.

DB keeps fractional life, truncates period and uses a tolerant integer month. The count representation saturates to unsigned 32-bit and is then interpreted as signed.

The rate is decimal-rounded to three places after calculating `1-(salvage/cost)^(1/life)`. The power path uses stored integer products for eligible whole exponents, a staged square root at exponent `0.5`, and otherwise `EXP(store(exponent*LN(base)))`.

Year one charges `(cost*rate)*(month/12)`. Each charge is published and subtracted from the current book. The final partial year forms the book quotient before applying the rate and remaining months.

**Special-casing audit.**

- The separate zero-exponent status check at `:138-153` is a plausible implementation of a power operation that does no arithmetic for exponent zero.
- The 32-bit interpretation and whole-power cutoff look sufficiently supported by boundary probes to retain. `:99-112,174-189`.
- The stored power behavior near extreme ratios and the final partial-year order should remain separate tests. Algebraically equivalent rewrites will change answers.

**Known wrong answers.** None listed in `K`. `L:131` says one earlier question remains held. I could not identify that particular question with enough confidence to call it closed.

### VDB

**Current calculation.** `P/depreciation_family.rs:267-424,425-517,525-671,695-752`.

The no-switch path evaluates declining-balance charges against a stored book, clips at salvage, and apportions endpoint years. The switched path processes the opening fraction, preceding whole periods and requested interval, switching to straight-line depreciation when that exceeds declining balance. Remaining life, book and fractional amounts participate in separate operations.

**Special-casing audit.**

- Exact repeated-state skipping and the `2^24`/`2^27` work bounds are implementation safeguards. They are not Excel numerical rules. Keep any unresolved long walk as an explicit refusal.
- The very small switch threshold is consistent with the family's high-word zero comparison. Preserve it pending direct switch-boundary probes. `:525-583`.
- `remaining_life -= take` at `:602` stands out next to the staged book and position subtractions. Test the two subtraction implementations on fractional lives before changing it.
- An empty requested interval can still require division and fail. The expression `end-start` alone cannot decide the result. `:695-752,835-848,908-951`.

**Known wrong answers.** `K:4482-4483` are formula-status refusals. `K:4484-4485` are early failures before a later invalid argument, at `C/financial.rs:722-725`. I found no recorded switched-depreciation numerical mismatch in this group.

### AMORDEGRC

**Current calculation.** `P/amor_depreciation_family.rs:28-44,116-195,221-252,371-489`.

Life is `CEILING(store(1/rate))`. Lives below three fail. The coefficient is 1.5 for lives 3–4, 2 for 5–6, and 2.5 thereafter. The date fraction uses the selected financial basis.

The first charge is `cost*store(adjusted_rate*fraction)`. A first charge that is not normal selects the annual schedule. The first published charge is rounded and clipped. Later book deductions generally retain the unrounded charge, with half-book and remaining-book terminal periods. Three-year lives have a separate schedule.

**Special-casing audit.**

- The distinction between a three-year life with and without an initial stub is supported by `T/f3_financial.rs:1097-1125`.
- The no-normal-stub condition at `:408-415` unifies zero-day and underflowed fractions. Keep its extreme-value tests.
- The `2^24` walk limit and unchanged-book shortcuts at `:430-489` are safeguards and mathematically justified termination opportunities.
- The fractional first period refusal at `:393-397`, exposed through `C/financial.rs:264-270`, is an explicitly unresolved domain.

**Known wrong answers and limit of the evidence.** All 36 rows in `K:30-65` concern that unresolved region. Identical literal calls have returned mutually incompatible answers.

| Recorded line | Formula | Excel |
|---|---|---:|
| `K:49` | `=AMORDEGRC(10000,40000,40180,500,0.5,0.15,1)` | 3057 |
| `K:52` | Same | `5E-324` |
| `K:58` | Same | `8.488016429E-314` |
| `K:60` | Same | `1.58180379193E-312` |

There is no defensible deterministic numeric rule in these observations. The repair should retain the typed refusal until controlled replay establishes a stable result or a reproducible public condition. Choosing 3057, truncating to period zero, or returning the most frequent tiny value would manufacture agreement.

### Shared financial failure — raised formula status

**High confidence.** `S/float_status.rs:4-38,103-107,222-263,369-389,448-484,565-626`.

The crate distinguishes operations that pass, clear or check the floating-point status. An unclassified operation under a raised status can return `NotImplemented { argument: None }`. RATE, VDB and XIRR occur in criterion classifications but are missing from the corresponding ordinary-formula classification.

The expected results in `K:4196-4205,4482-4483,4581` show that the calculation proceeds, and a later checked ROUND can still observe the status.

The smallest repair is to classify these three functions as passing the ordinary formula status, with independent tests for successful and erroneous results. Preserve their criterion behavior. This accounts for 13 recorded rows without changing a financial iteration.

This is separate from the other lane's scalar-reading work.

### Financial Excel questions

Use `Z1=ROUND(8E+307*2,-308)` for the status controls. Each row below gives a prediction or an explicit competing prediction.

| Formula or paired formulas | Prediction and purpose |
|---|---|
| `=IF(Z1,1,2)*0+RATE(10,-100,1000)` | `-1.963351707292562E-10`. Status passes. `K:4203`. |
| `=IF(Z1,1,2)*0+IFERROR((RATE(10,-100,1000)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` | `1`. Substitute `VDB(1000,100,5,0,1)` and `XIRR({-100,110},{45000,45365})` for RATE, also `1`. `K:4196,4482,4581`. |
| Same status formula with `RATE(10,100,1000)` and `RATE(10,-100,1000,0,0,-2)` | `11` in both cases. The status survives an error result. `K:4200-4201`. |
| `=RATE(1,0,1,-2,0,-1+2^-40)` and guess `-1` | `1`, then `#VALUE!`. Starting and final domains differ. `T/f3_financial.rs:3738-3768`. |
| `=RATE(360,-599.55,100000,0,0,0.455)` and guess `.46` | Finite, then `#NUM!`. Retest `.454`, `.456` as independent neighbors. `P/financial_time_value_family.rs:425-428`. |
| `=RATE(10,0,0,0)` | `#NUM!` from the flat objective. `P/financial_time_value_family.rs:520-565`. |
| `=RATE(-1E20,1,0,1500,1,0)` and timing `0` | `0x3f45dc22d6d33262`, then `#NUM!`. `T/f3_financial.rs:458-485`. |
| `=XIRR(VSTACK(-1,2^67),{45000;45365},0.1)` and exponent 68 | `0x441ffffffccccccd`, then `#NUM!`. Repeat with guess 1 and exponents 72/73. `T/f3_financial.rs:6029-6046`. |
| `=XIRR({-1000,1000.000019},{45000,45365},-1E-300)` and second flow `1000.000021` | `-5E-301`, then `#NUM!`. Ask exactly `1000.000020` at several scales. `P/cashflow_rate_family.rs:762-776`. |
| `=XIRR({-100,100},{45000,45365},3E-308)` and guess `4.5E-308` | `0`, then `2.25E-308`. `C/financial.rs:676-679`. |
| `=XIRR({-100,110},{45000,#DIV/0!},-1)` and guess `-1+2^-40` | `#NUM!`, then `#DIV/0!`. Test the original `A7` as a third case. `C/financial.rs:657-675`, `K:4580`. |
| `=XIRR({-100,110},{45000,44999})` | Predict a solver result or solver `#NUM!` after discounting. Compare with swapped, translated dates to establish whether an earlier-date prohibition exists. `P/cashflow_rate_family.rs:94-143,662-705`. |
| `=YIELD(44013,44562,0.05,100,100,2,0)` | Exactly `0.05`. Repeat on the adjacent settlement days to force fractional coupon exponents. `T/f3_financial.rs:3188-3206`. |
| `=YIELD(44927,47119,0,2^40,2^34,1,0)` | `0xbff7fffffffffffc`. Repeat one day after settlement to test rejection of negative bases at fractional exponents. `T/f3_financial.rs:3208-3239`. |
| `=YIELD(DATE(2024,7,1),DATE(2025,1,1),0,3E-306,1E-306,1,0)` and price `1E-306` | `-2`, then `0`. `B:714-732`. |
| `=ACCRINT(44000,45180,45100,0.05,1000,2,0,TRUE)` | `150.69444444444443`. Numeric `-0.5` should agree. Text `"1"` should yield `#VALUE!`. `C/bonds.rs:253-281`. |
| `=ACCRINT(42845,43009,42846,0.037,997.5,2,1,FALSE)` | `0x3fb9d0a93638bd5b`. Repeat with settlement at first coupon and one day either side, frequencies 1, 2, 4 and bases 0–4. `T/witnesses/ACCRINT.json:10`. |
| `=DB(100,25,2,1,6)`, periods 2 and 3 | `25`, `37.5`, `9.375`. Period 4 should be `#NUM!`. `P/depreciation_family.rs:172-245`. |
| `=DB(1E-300,1E10,4.4E307,0.5,6)` and life `4.5E307` | `2.5E-301`, then `#NUM!`. `P/depreciation_family.rs:138-153,1170`. |
| `=DB(1,10,1/(2^32-2),0.5,12)` and denominator `2^32-3` | `.99`, `.999`. These are small-period calls despite the large exponent. `P/depreciation_family.rs:99-105`. |
| `=VDB(0.5,0,2,2,2,2)` and no-switch `TRUE` | `#DIV/0!`, then `0`. Also test `=VDB(100,0,0,0,0)` for `#DIV/0!`. `T/f3_financial.rs:2395-2421,2459-2471`. |
| `=VDB(100,0,5,0,1,1)` and factor `1±2^-50` | Exactly `20` at the tie. Below it, predict `20` under switching. Above it, predict the larger declining charge. Repeat with no-switch enabled. `P/depreciation_family.rs:525-610`. |
| `=VDB(1000,100,5.1,0.3,4.7,1.6)` | Predict the result of the stored book recurrence. Compare staged and binary64 remaining-life subtraction, and split the interval at `2.3` to identify resets. `P/depreciation_family.rs:584-610`. |
| `=AMORDEGRC(100000,40000,40000,0,p,0.4,3)` for `p=0,1,2,3` | `60000,24000,9600,3840`. With first period 40365, predict `60000,20000,20000,0`. `T/f3_financial.rs:1097-1108`. |
| `=AMORDEGRC(100000,40000,40000,0,2,0.5-2^-54,3)` and rate `0.5-2^-53` | `#NUM!`, then `4688`. `T/f3_financial.rs:1123-1125`. |
| `=AMORDEGRC(10000,40000,40180,500,0.5,0.15,1)` | Predict instability under repeated independent Excel sessions. Repeat at `2^-40`, `.25`, `.75`, `1-2^-40`, `1` and `1+2^-40`. Equal cost and salvage should give zero. `K:49,52,58,60`, `P/amor_depreciation_family.rs:393-397`. |

For the remaining bond coverage, include invalid frequency 3, basis 5, equal settlement and maturity, zero price, zero redemption, accrued-interest settlement before issue, and a direct error in the method argument. The valid frequency/basis cross-product and adjacent coupon days are more informative than many random par-price cases. `B:624-693,1137-1200`, `C/bonds.rs:253-281`.

---

## 3. LINEST, LOGEST, TREND and GROWTH

### Current numerical kernel

All four functions share the same fitting machinery in `R`.

| Function | Computation and source |
|---|---|
| LINEST | Fits the linear model, returns slopes in reverse predictor order, then the intercept or zero. Optional statistics occupy five rows with unused cells padded by `#N/A`. `R:901-1094`. |
| LOGEST | Fits the logarithm of positive observations, exponentiates the fitted coefficients and intercept, and reports regression statistics on the log scale. `R:789-845,1056-1094`. |
| TREND | Applies stored coefficient-by-predictor products and sums in predictor order, then adds the intercept. Preserves the applicable prediction shape. `R:789-845,1097-1150`. |
| GROWTH | Fits the logarithmic model, multiplies individual `EXP(coefficient*x)` terms in order, then applies the exponential intercept. Intermediate underflow matters. `R:789-845,1097-1150`. |

The numerical algorithm is **column-pivoted Householder QR**, with centering when a constant is present. `R:351-464,505-729`.

The important operation sequence is:

1. Establish orientation, predictor count and the constant column.
2. Compute stored means and centered columns where required.
3. Select a pivot from the running column remainders.
4. Construct the Householder reflector with the sign opposite the first element.
5. Apply the stored dot product and reflector factor `(2*dot)/vv`.
6. Back-substitute through the triangular factor.
7. Undo the pivot order and recover the intercept by subtracting coefficient–mean products in original predictor order.

Statistics use the transformed residual tail for SSE. Degrees of freedom depend on retained rank. Coefficient variances derive from the triangular inverse, with the stored multiplication and division order preserved. `R:901-1053`.

This is the right algorithm family. The remaining evidence does not justify replacing it with normal equations or a general-purpose least-squares library.

### Conditions that look fitted

**Supported numerical thresholds.** The `2^-41` remainder test, equality sense, and separate reflector test are identified by a substantial rank-boundary experiment. Four retained examples lie exactly on the threshold. Recalculating the remainder from column entries changed the side of the comparison on 11 of 96 probes. `R:505-523`.

The constant-column placement, pivot ties and all-tiny no-constant case at `R:535-621` deserve explicit retention tests. The source itself acknowledges unresolved private QR and residual arithmetic at `R:521`.

**Doubtful conditions.** The special validation sequence for exponential regression with a referenced exceptional flag at `C/statistics.rs:783-821`, together with the direct-versus-reference distinction and callable early return at `:727-752`, is difficult to reconcile with every recorded row. Its own comments acknowledge varying answers for directly supplied flags.

### Known wrong answers by cause

#### A. Validation discards observation order — certain

`K:764,3966-3971`, `R:152-161,199-207,290-306,834`.

The matrix reader reduces all later invalid observations to one `y_non_numeric` Boolean. The common validation layer then returns `#VALUE!` before the logarithmic transformation sees an earlier zero or negative number.

Excel returns `#NUM!` in the recorded cases with a nonpositive observation followed by text.

**Replacement.** Preserve shape and the existing early structural checks. Replace the global Boolean for subsequent observations with an ordered validation pass. At each observation, classify the value and apply the exponential-domain test before visiting the next one.

The unresolved question is whether Excel gives the first defect precedence or scans all numeric values for logarithm-domain violations. Reverse-order questions below decide this.

#### B. Callable values lose their role — likely

`K:766-768`, `C/statistics.rs:701-715,744-781`.

A callable used as GROWTH's new predictors should yield `#VALUE!`. A callable used as known predictors should produce a structural `#REF!` in these layouts. A pre-existing shape mismatch should also win over the new-predictor callable.

The current wrapper already attempts to turn callables into held errors. Check the full formula evaluator route before editing the fit. The recorded `#CALC!` suggests that some calls may be escaping before this wrapper.

#### C. Flag evaluation and floating-point status — evidence conflicts

`K:765,3958-3959,3965,4426`, `C/statistics.rs:727-764,783-821`.

The direct callable-before-stats example in `K:3958` conflicts with the behavior documented at `C/statistics.rs:743`. The exponential functions also have recorded variability for directly supplied exceptional flags.

The smallest design is a single ordered flag-evaluation phase with explicit status effects, followed by shape/domain validation. Keep referenced first-cell behavior separate where Excel evidence distinguishes it. Re-ask the conflicting cases before selecting precedence.

#### D. Wide spills — unresolved

`K:3960-3962,4427`, `R:290-306`, `D/stats-r11-s06b`.

The printed top-left results agree, including the exact hexadecimal values in two cases. A row whose first cell agrees does not identify the incorrect coefficient.

The likely fault is a later coefficient, padding cell, shape, spill result, or comparison method. Capture the full output with explicit `INDEX` selections and include the rank and residual statistics. Do not change the 65-column limit on this evidence.

### Recorded numerical controls

`R:1240-1248` supplies useful controls for `y={1.5;3;2;7}`, `x={1;2;3;4}`, with the prediction at 5.

| Function | Constant true | Constant false |
|---|---|---|
| LINEST first coefficient | `3ff8cccccccccccd` | `3ff6222222222222` |
| LOGEST first coefficient | `3ff863db0dee8881` | `3ff83e1fda670e53` |
| TREND | `401d000000000000` | `401baaaaaaaaaaaa` |
| GROWTH | `40202a725cde2cb8` | `401ff129820b706a` |

A particularly useful near-collinear case is `T/f1_stats.rs:7220-7249`. The intercept standard error is `0x3fcaf6fd4fb22b5e`. It exercises substantially more of the kernel than a perfect line.

### Regression Excel questions

| Formula | Prediction |
|---|---|
| `=LOGEST({-1;"b";3},{1;2;3})` | `#NUM!`. Recorded. |
| `=LOGEST({"b";-1;3},{1;2;3})` | `#VALUE!` under first-defect order. |
| `=LOGEST({1;"b";-1},{1;2;3})` | Predict `#VALUE!`. `#NUM!` would indicate a global positivity scan. |
| `=GROWTH({1;0;"b"},{1;2;3},4)` | `#NUM!`. |
| `=GROWTH({1;"b";0},{1;2;3},4)` | Predict `#VALUE!`. |
| `=LOGEST({1,-1;"b",4},{1,2;3,4})` | `#NUM!`. Repeat after transposition to distinguish row-major validation from observation order. |
| `=LOGEST({1;-1;3},{1;"b";3})` | Predict `#VALUE!` if known X is checked before subsequent Y. |
| `=GROWTH({-1;2;3},{1;2},LAMBDA(x,x))` | `#REF!` from shape first. |
| `=GROWTH({1;2;4},{1;2;3},LAMBDA(x,x))` | `#VALUE!`. |
| `=GROWTH({1;2;4},LAMBDA(x,x))` | `#REF!`. |
| `=COLUMNS(LINEST(SEQUENCE(66),SEQUENCE(66,64)))` | `65`. |
| `=COLUMNS(LINEST(SEQUENCE(66),SEQUENCE(66,65),FALSE))` | `66`, including the final zero intercept. |
| `=LINEST(SEQUENCE(66),SEQUENCE(66,65),TRUE)` | `#REF!`. |
| `=LINEST(SEQUENCE(67),SEQUENCE(67,66),FALSE)` | `#REF!`. |
| `=ROWS(TREND(SEQUENCE(66),SEQUENCE(66,64)))` | `66`. Capture `INDEX` at 1, 2, 32, 65 and 66. |
| `=INDEX(LINEST({1;2;4;7},{1,2;2,4;5,10;4,8.0001},TRUE,TRUE),2,3)` | `0x3fcaf6fd4fb22b5e`. |
| `=INDEX(LINEST({1;2;3;4},{1,2;2,4;3,6;4,8},TRUE,TRUE),4,2)` | `2` residual degrees of freedom. Exactly one predictor survives. |
| `=INDEX(LINEST({1;2;3;4},{1,2;2,4;3,6;4,8},FALSE,TRUE),4,2)` | `3` residual degrees of freedom. |
| `=GROWTH({1;2;4},{1;2;3},4)` | Approximately `8`. Record the word, since exponentiating a summed dot product can differ. |
| `=GROWTH({1;2;4},{1;2;3},2000)` | Predict `#NUM!`. |
| `=GROWTH({1;2;4},{1;2;3},-2000)` | Predict zero. |
| `=LOGEST({1E-300;1;1E300},{1;2;3})` | Predict a fitted result or coefficient overflow determined after the logarithms. Capture each coefficient separately. |

For the rank transition, generate a pair of centered, orthogonal vectors of equal norm and use predictors `x` and `x+δz`. Ask at `δ=2^-21`, `2^-20.5` and `2^-20`, together with neighboring representable values. The predicted transition is where the stored remainder ratio reaches `2^-41`. Capture degrees of freedom with each column order and with an extra zero column. The existing rationale is `R:505-523`.

---

## 4. FORECAST.ETS and its companions

This family needs three independent repairs: timeline preparation, forecast evaluation at the integer-horizon boundary, and automatic period detection. The smoothing model should have its own retention tests before any of those changes.

### 4.1 What each function computes

| Function | Current result | Source |
|---|---|---|
| FORECAST.ETS | Prepares a regular timeline, fits an additive exponential-smoothing model, and evaluates level, trend and seasonal phase at the requested horizon. Fractional targets interpolate. | `E:2651-2750,4554-4755,4857-5052` |
| FORECAST.ETS.CONFINT | Uses the fitted error variance, additive-state forecast variance and an inverse-normal quantile. Interpolates variance at fractional horizons. | `E:2763-2825,4903-5019` |
| FORECAST.ETS.SEASONALITY | Detrends the series, computes a tapered spectrum and autocorrelations, and selects a candidate period. Returns zero when the detector finds no usable season. | `E:2917-2933,3377-3541,3542-4521` |
| FORECAST.ETS.STAT | Returns alpha, beta, gamma, MASE, SMAPE, MAE, RMSE or prepared timeline step for selectors 1–8. | `E:2610-2646,2731-2737,4683-4690,4984-4986` |

All four share the observation preparation and validation code at `E:61-105,4757-4852`. The option domains include integral seasonality 0–8784, completion 0 or 1, aggregation 1–7, and confidence in `[0,1)`.

### 4.2 Timeline preparation and its fitted conditions

**Done on 2026-12-22, the same way as the season detection (4.6).** 58 special branches were switched off
one at a time and then together. Those that changed nothing on ordinary timelines are gone, about 1,500
lines: gaps of 2^31 steps and more, durations that cancel, times past the double range, Excel's own
sort order, end-of-run ties, and extended precision in the histogram. What is left is the histogram,
the run of times that anchors the count, the calendar steps and the filling of gaps.

| Timelines | Trimmed |
|---|---:|
| Ordinary uneven ones, step and forecast, asked after the choice of branches (Excel 16.0.20625) | 600 of 600 to the last bit, as before |
| 8,000 and 12,000 more formulas against the code before | 2 and 1 differ |
| Built at the limits (fb1): FORECAST.ETS, CONFINT, STAT | at least 907 of 1,043, 262 of 313, 1,569 of 2,555; before, all |

The 600 are in `crates/calc-func/tests/fixtures/ets-timelines.tsv`. The table below describes the code before that.

The timeline implementation combines several recognizers.

| Source | Current condition or algorithm | Assessment |
|---|---|---|
| `E:120-250` | Calendar-step recognition with year-gap bands, month/quarter/half-year tolerances and short-history counts. | Doubtful edges. Reconstruct a general date-grid rule. |
| `E:331-356` | Relative and absolute tolerances, including `1E-9`, `3E-7` and percentage tests. | Separate the units and identify which comparison each tolerance belongs to. |
| `E:360-485` | Histogram limits including 2999 bins, minimum `1E-5`, additional bins and 15% conditions. | Likely approximating an underlying binning procedure. |
| `E:594-695,699-1105` | Spread/minimum-gap scaling, special counts of occupied bins, `2^50` boundaries, split-three and first/fourth-bin choices. | Several clearly fitted branches, especially `:859-936,1068-1104`. |
| `E:1221-1319` | Sorting changes around eight observations. Unordered times compare equal and are then replaced by the preceding finite time. | The replacement direction is contradicted by recorded answers. |
| `E:1337-1415,1435-1573` | Folded extreme endpoints, enormous gaps, special penultimate-gap handling and bounds on reconstruction. | Separate representability, anchor selection and resource limits. |
| `E:1696-1707,1719-1859` | Missing-point limit, duplicate aggregation, backwards grouping, interpolation or zero completion. | General mechanism is credible. Preserve each accumulation order. |
| `E:1885-2328` | Candidate anchors, gap tests around 90–110% of the step and scored runs. | Consolidate after independent step and anchor tests. |

The current high-gap allocation bounds, including the million-scale limits in `E:1435-1573`, should remain explicit safety limits unless there is a proven equivalent that avoids materializing the timeline.

### 4.3 The smoothing kernel

The likely source family is **additive Holt–Winters exponential smoothing, ETS(A,A,A)**, with Excel-specific initialization and a discrete parameter search.

The principal numerical operations are at `E:2345-2441,2467-2602,2651-2748,2840-2916,4523-4715`.

**Nonseasonal initialization.** Compute a one-indexed raw-moment regression slope. Histories shorter than seven observations are extended from their first two phases and this trend to seven observations. The search operates on the extension. Final updates use the actual history.

**Seasonal initialization.** Extend short histories to `CEILING(3.5*p)` using phase regressions. The phase slopes are averaged and converted from cycles to observations. Apply a subtract-first moving average over `2p` points within the first `5p` observations, form the phase residuals, then center them. Preserve the order of additions and subtractions in the residual means. `E:4535-4627`.

**State update.** The working model predicts from the previous level, trend and current seasonal state. In simplified notation,

```
prediction = (level + trend) + season[phase]
error      = observation - prediction
level      = (level + trend) + alpha*error
trend      = trend + beta*error
season     = season + gamma*error
```

The actual stored operations and the validation-tail branches in `E:2467-2536` determine final bits. Holdout periods advance the state without using the held-out observation to correct it.

**Search.** The nonseasonal grid has 25 parameter pairs. Seasonal candidates use the triples at `E:2840-2916`. The winning score is chosen with a strict comparison, so enumeration order matters. The validation tail above ten points is

```
MIN(FLOOR(0.4*n), MAX(10,2*p,CEILING(n/5)))
```

The trend-stability test has a distinct tail, including different ceiling and floor counts for odd histories. `E:2432-2441,2559-2602`.

**Conditions needing scrutiny.**

- The search bound that stores a tenth of the best score and subsequently converts it back has distinguishing recorded arithmetic. Keep its order. `E:2683-2695`.
- The separate five-candidate table for five observations and period two is suspicious as an implementation design. It has strong observed support from 655 selections and 120 further probes. Determine whether the full grid plus initialization, pruning and tie order naturally produces the subset. `E:4523-4533`.
- The explicit-period feasibility test `7*n >= 10*(p+1)` is supported across numerous previously unseen period lengths. Keep the integer comparison. `E:4720-4729`.
- The nonseasonal gamma of `2^-52`, rather than zero, is an established observable result. `E:2659-2666,2731-2735`.
- The code acknowledges remaining rounding uncertainty in the short-history regression at `E:2667-2670`. Treat this separately from detection.

A useful recorded control is `T/captures/dcj9k_r39_ets/sections/dcj9k_r39_ets.capture.json:15-25,897-907`, containing forecast `0xbff31da965c62a36`, confidence interval `0x3ff7ab98e9517d88`, zero period, alpha `.998`, beta `.899`, gamma `2^-52` and step 1.

### 4.4 Known timeline errors

#### A. Interior unordered timestamps are grouped backwards incorrectly

**High confidence for five recorded rows.** `K:296-300`, `E:1287-1314,1368-1394,1719-1785`, `D/stats-r11-s01`.

The recorded six observations are `10,12,15,14,18,21`. The cell C7 contains the exceptional timestamp.

The source replaces each such interior timestamp with the preceding finite timestamp. I replayed the nonseasonal smoothing arithmetic with the two possible groupings.

| Timeline and completion | Current grouping gives | Group with following observation | Recorded Excel |
|---|---:|---:|---:|
| `1,C7,3,4,5`, interpolate | 18.5049665809595 | 19.270595409726404 | 19.270595409726404 |
| `1,C7,3,4,5`, zero | 18.166114787419414 | 21.139577671727235 | 21.139577671727235 |
| `1,2,3,C7,5,6`, interpolate | 22.84300474294822 | 21.513971814860323 | 21.513971814860323 |
| `1,2,3,C7,5,6`, zero | 20.990646282061824 | 19.747106821399445 | 19.747106821399445 |

The interpolated six-point case occurs twice, once with automatic detection and once with seasonality zero.

For the five-point example the proposed prepared data are `10,11.75,13.5,14,18`. The unordered reading 12 joins 15 at timestamp 3, and completion fills timestamp 2. The six-point example similarly averages 14 and 18 at timestamp 5.

**Smallest design.** Retain original timestamps through sorting and anchor determination. Assign duplicate membership during the existing backwards slot walk. An interior unordered reading then naturally joins the next established slot. Do not implement a special case for positions 2 or 4.

This also provides a plausible cause for `K:301-303`. Those longer histories need separate confirmation.

#### B. Invalid duration and anchor ordering

`K:304-308,695`, `E:1368-1394`.

The blanket test that either of the final two supplied timestamps is unordered yields `#DIV/0!` at `E:1391-1393`. `K:304` shows a valid forecast with the penultimate timestamp unordered.

The shuffled histories also expose different failure orders for no anchor, no usable duration and a refused timeline. The same timeline failure affects STAT selector 8, which should not require a smoothing fit.

**Proposed rule.** Establish the usable step and an aligned run from the original observations. Determine the final usable slot and its duration in the same backwards traversal that assigns values. Decide which error applies from the failed operation. A separate unconditional penultimate-timestamp condition is too broad.

Confidence is medium. The recorded cases do not yet establish the full sort behavior.

#### C. Extremely large inverted endpoint

`K:295`, `E:1337-1395,1435-1514,4857-4867`.

The timeline `VSTACK(-C6,2,3,4)` with a largest-finite leading magnitude should give `#NUM!`. The current preparation admits it and produces `15.974030076`.

This looks like an endpoint, duration or index-representability error. It should be isolated from the unordered-number repair. In particular, dropping a finite extreme endpoint is not justified simply because the interior forms a regular series.

### 4.5 Last-bit forecast errors at the horizon limit

**Four distinct recorded misses.** `K:294,309-312`, `E:2752-2760,4925-4979,5041-5050`.

All are fractional horizons between `2^31-1` and `2^31`.

The phase selection clamps at `2^31-1`. Consequently the two endpoint forecasts have the same seasonal phase. The current implementation evaluates and rounds both forecasts, subtracts them, multiplies the rounded difference by the fraction, then adds it to the lower forecast.

This needlessly obtains a small trend by subtracting two large rounded results.

I reconstructed the histories from `D/stats-r10-hz2`, `D/stats-r10-hz3` and `D/stats-r11-s01`, accounting for Excel's formula-literal precision. With the corresponding fitted states, using the fractional trend directly reproduces all four Excel words.

| Recorded source | Existing result | Excel | Lower forecast plus stored fractional trend |
|---|---|---|---|
| `K:309` | `41b950eebc85bc92` | `41b950eebc85bc93` | `41b950eebc85bc93` |
| `K:310` | `41bfd9a65280d18b` | `41bfd9a65280d18a` | `41bfd9a65280d18a` |
| `K:311` | `418b810a741a597d` | `418b810a741a597c` | `418b810a741a597c` |
| `K:312` | `41f0922a45a70c48` | `41f0922a45a70c47` | `41f0922a45a70c47` |

**The replacement remains undecided.** Both of the following hypotheses fit these four answers.

1. Excel forms the lower forecast, then adds a stored fractional trend when the phase is unchanged.
2. Excel directly evaluates the fractional expression from its level, horizon times trend, and seasonal component, with a different final store.

A more general version of the first hypothesis would interpolate the state difference `trend + (next_season-current_season)` instead of subtracting complete forecasts.

The next questions distinguish those possibilities. Do not add a correction of one ulp at `2^31`.

### 4.6 Automatic seasonality — replace the selection algorithm

**Done on 2026-12-22 by trimming, not replacing.** A detector written new from the general rules below, about
100 lines, reached 1,731 of the 2,335 recorded histories but only 260 of 320 new ordinary ones; the
detector of the day had 315 of those 320. So its rules were kept and its branches switched off one
at a time. 22 of 34 special branches and all comparisons of last bits went without losing one
ordinary answer:

| Histories | Before | Trimmed |
|---|---:|---:|
| New ordinary ones, used while trimming (Excel 16.0.20625) | 315 of 320 | 315 |
| A second new set, asked after the trimming | 397 of 400 | 396 |
| Earlier fresh ones (sweep280 r9 to r13) | 556 of 608 | 559 |
| Saved example rows (ig1, lt1), each history once | 405 of 479 | 410 |
| Built on a tie between two periods (fb1), each history once | 514 of 514 | 392 |

The independent check then found an ordinary weekly history whose season was read as two. A sharp pattern
makes the correlation crest at one lag alone, too narrow for a hill, and only the doubled window shows it.
The two conditions on that window (at its edge, or the second harmonic) were replaced by three: the
frequency is a strong one, twice the window lies in the history, and the correlation crests at half the
lag. On 496 seasonal histories asked of Excel for this (half of them picked where the old and a first new
rule differ) 495 agree, 311 before; the earlier sets agree as before or better, but for two histories on a
tie. The last two conditions were read from this same set, so 300 more histories of the same kind, not seen before, were asked: all 276 that Excel answered agree
(264 before the repair).

A cycle of five and a half points gives hills at 5 and 11 and a spectrum whose period is 6. Excel returns
11 where its frequency has at least half the power of the one at 5, else 6: all 51 kept histories of this
kind agree since 23 December, 18 of them newly. An exact cycle of 11 whose spectrum says 5 stays 5 in Excel
(`2;4;6;5;3;2;4;8;8;6;3` seven times). What still differs are histories at the tie between a cycle and its half.
Of 47 histories not seen before, most of them with cycles of 5.5, 6.5 and 7.5 points, 46 agree; the rule before
this repair does as well on them. `ets-rules-differ.txt` has 40 on which the two rules differ.

The sets are in `crates/calc-func/tests/fixtures/ets-seasons.tsv`. The line numbers and the inventory below describe the code before that.

**Recorded scope.** `K:314-692`.

I counted the 378 recorded rows by the direction of the wrong period.

| Failure type | Recorded rows |
|---|---:|
| Excel returns zero, DNA Calc selects a season | 196 |
| Excel selects a season, DNA Calc returns zero | 89 |
| Both select seasons, but the periods differ | 93 |

These categories include repeated saved examples. They demonstrate both over-detection and missed detection. Merely tightening a threshold cannot resolve the whole population.

#### Current detector and fitted-code inventory

The source names **AUTOPERIOD**, attributed there to Vlachos, Yu and Castelli, 2005. This is a credible algorithm family for investigation. The attribution in `E:3512-3541` is an implementation hypothesis, not proof of Excel's implementation.

| Source | Current behavior | Assessment |
|---|---|---|
| `E:2917-2933` | Linear detrending and centering. | Retain as a separately measurable stage. |
| `E:2966-3281` | Multiple algebraic hill, flank, slope and tie tests. | Doubtful. Establish one piecewise-linear fitting convention. |
| `E:3283-3293` | Fundamental amplitude on trailing complete cycles of raw observations. | Doubtful tie breaker. It can reintroduce trend and change with truncation. |
| `E:3377-3430` | Direct paired spectral powers, standardization, Nyquist adjustments and short-history exceptional arithmetic. | Preserve a reference spectrum while testing normalization. |
| `E:3433-3489` | Spectral outlier detection around 2.5 standard deviations. | Plausible candidate generator. Its interaction with the dominant-bin test is unresolved. |
| `E:3492-3510` | Exact comparison of `peak/second >= (2n-3)/n`. | Strong boundary evidence for the short-history rule. The special `1.4` at `n=5` is the same formula. |
| `E:3542-3660` | Cosine taper involving `floor(n/10)` endpoints, DFT powers and lag correlations with an unbiased adjustment. | Credible core. Verify its centering, normalization and endpoint order. |
| `E:3670-3750` | Isolated high correlations, three-lag and tail confirmations, including `0.45`. | Doubtful where separate short-period votes substitute for a single hill criterion. |
| `E:3753-3873` | Alternate and mirrored piecewise-linear splits. | Clear accumulation of competing rules. |
| `E:3874-3972` | Alternate minimum-error and scaled segment comparisons. | Clear. Select one objective and tie rule. |
| `E:3973-4012` | Reciprocal-frequency candidate windows, special period rounding, top-three and fourfold-power tests. | Doubtful. Period rounding also differs from the earlier short-history calculation. |
| `E:4032-4340` | Named short-period cases, doubled windows, recovery of subharmonics and special period-eleven confirmation. | Clear. |
| `E:4343-4403` | Separate two-candidate competitions, six-versus-eleven logic, power factor two, and competing normalization conventions. | Clear. Audit the units at `:4392`. |
| `E:4417-4519` | Three, four and six completed cycles of eleven, five cycles of nine, simultaneous periods 4/5/9, and specific lag comparisons such as `u[13]>u[14]`. | Clear. Remove as a group when the general selector is established. |

The strongest evidence of overfitting is `E:4481-4504`. The code explicitly considers whether the current period is nine, the dominant period is five, another bin confirms four, the adjacent bins have particular messages, and two particular correlations have a chosen ordering. This is a condition on one observed harmonic configuration, with no general explanation for analogous odd periods.

#### Why a simpler maximum-correlation rule also fails

`K:541-544`, `D/stats-r13-v1a1`.

I decoded two saved histories and calculated detrended, unbiased lag correlations.

| History | Excel period | Existing period | Correlation at 6 | Correlation at 11 | Leading spectral bin |
|---|---:|---:|---:|---:|---:|
| `A1:A62` | 6 | 11 | approximately .7388 | approximately 1.0026 | 11 |
| `D1:D68` | 11 | 6 | approximately .7116 | approximately 1.0019 | 12 |

The strongest spectral estimates are approximately 5.636 and 5.667. Both would round to six. Both have a larger lag-eleven autocorrelation. Excel chooses different periods.

This pair is valuable because it excludes both the strongest raw correlation and the rounded strongest frequency as sufficient general rules. Unbiased finite-sample autocorrelation can exceed one here.

#### Replacement design

I would preserve the existing smoothing machinery and implement one independently testable automatic-period pipeline.

1. **Detrend and center.** Establish the precise stored means, linear slope and residual order. Test affine offsets and trend additions.
2. **Form one power spectrum.** Identify whether Excel uses tapered residuals, the normalization, Nyquist weighting, treatment of zero power and eligible bins. At the small workbook sizes involved, a direct DFT is adequate for identifying arithmetic.
3. **Generate candidate frequency intervals.** Derive the lag interval from a spectral bin's frequency boundaries. Use one rounding convention for conversion between bins and periods.
4. **Form one lag-correlation sequence.** The existing evidence suggests the unbiased quantity `sum(residual[i]*residual[i+k])/energy * n/(n-k)`. Test the order of division and multiplication independently.
5. **Fit one hill.** Use a single two-segment least-squares split over the candidate interval. Determine whether the split point belongs to both segments or one, whether the objective is total SSE or the sum of segment MSEs, and whether slopes must bracket zero or their outer flank.
6. **Validate harmonics uniformly.** Test the candidate and its integer multiples and subdivisions using the same window, power normalization and comparison order. Use evidence from periods 7/13, 8/15, 9/17 and 10/19 to decide generality.
7. **Select the winner.** Establish ranking and tie behavior using controlled mixtures. Every compared power must have the same normalization. This is particularly important at `E:4377-4392`.
8. **Freeze the selector.** Apply it to a fresh set of shapes and lengths that did not participate in choosing it.

The existing short-history dominant-bin boundary deserves independent retention. The long-history recovery logic should be replaced together, so none of the period-specific overrides masks the behavior of the general algorithm.

I cannot identify a unique complete numerical detector from the available recordings. The AUTOPERIOD family, tapered spectrum and piecewise-linear lag-window verification are the strongest starting hypothesis.

### 4.7 CONFINT and STAT

**CONFINT.** `E:2763-2825,4903-5019`.

The confidence calculation uses the additive-state forecast-error variance. In the source's notation, with horizon `h`, period `p`, and completed seasonal repetitions `k`, the two parts are

```
1 + (h-1) * ((h*alpha*beta + h*(2h-1)*beta*beta/6) + alpha*alpha)

gamma*k * ((2*alpha+gamma) + p*beta*(k+1))
```

The integer term `2h-1` has signed 32-bit behavior. Negative variance is clamped after interpolation. The quantile probability uses stored `1-(1-confidence)/2`. A probability rounded to one selects `z=1` at `E:2815-2819`. That fallback is odd but has sixteen reported discriminating observations. Retain it with a direct test.

`K` contains no separate CONFINT failure group. The function inherits timeline and detector risk.

**STAT.** `E:2610-2646,2731-2737,4683-4690,4984-4986`.

MAE and RMSE use the validation tail. RMSE stores each error square and the running sum. SMAPE treats a zero denominator separately. MASE uses a first-difference scale from the fitting prefix, or the full history where there is no separate tail.

`K:695` is a shared timeline failure. Selector 8 should be answered immediately after successful timeline preparation.

### 4.8 ETS Excel questions

For the first group let `A1:A6` contain `10,12,15,14,18,21`, `B1:B6` contain `1,2,3,4,5,6`, and C7 contain the value used in `D/stats-r11-s01`.

#### Timeline and aggregation

| Formula | Prediction |
|---|---|
| `=FORECAST.ETS(6,A1:A5,VSTACK(1,C7,3,4,5),0,1)` | `19.270595409726404`. |
| `=FORECAST.ETS(6,{10;11.75;13.5;14;18},{1;2;3;4;5},0)` | The same word as the preceding formula if the proposed grouping is correct. |
| `=FORECAST.ETS(6,A1:A5,VSTACK(1,C7,3,4,5),0,0)` | `21.139577671727235`, equal to the completed series `10,0,13.5,14,18`. |
| `=FORECAST.ETS(7,A1:A6,VSTACK(1,2,3,C7,5,6),0,1,4)` | Predict equality with `=FORECAST.ETS(7,{10;12;15;16.5;18;21},B1:B6,0)`, if aggregation 4 takes the maximum of 14 and 18. |
| `=FORECAST.ETS(7,A1:A6,VSTACK(1,2,3,C7,5,6),0,1,7)` | Predict equality with `=FORECAST.ETS(7,{10;12;15;23.5;32;21},B1:B6,0)` for a sum of 32. |
| `=FORECAST.ETS.STAT(A1:A6,VSTACK(1,2,3,4,C7,6),8,0)` | Predict step `1` if the earlier aligned run is sufficient. Tests the penultimate-time rule. |
| `=FORECAST.ETS.STAT(A1:A6,VSTACK(1,2,3,4,5,C7),8,0)` | Predict `#DIV/0!` from the unresolved final duration. |
| `=FORECAST.ETS(5,A1:A4,VSTACK(3,C7,2,4),0)` | `#NUM!`. `K:305`. |
| `=FORECAST.ETS(5,A1:A4,VSTACK(4,2,C7,3),0)` | `#DIV/0!`. `K:306`. |
| `=FORECAST.ETS.STAT({10;12;15;14},{1;2;3;4},8)` | `1`. Reverse both vectors, still `1`. |
| `=FORECAST.ETS.STAT(A1:A6,{1;2;2;3;4;5},8,0,1,1)` | `1`. Repeat for every aggregation 1–7. The step should be invariant. |
| `=FORECAST.ETS.STAT(A1:A6,DATE(2024,SEQUENCE(6),1),8)` | Predict a recognized monthly calendar step. Compare with `DATE(2024,SEQUENCE(6)+1,0)` and a one-day perturbation of February. Capture the numeric step separately. |
| `=FORECAST.ETS(7,{1;2;3},{1;2},-1)` | `#N/A` from unequal lengths. |
| `=FORECAST.ETS(7,{1;2;3},{1;2},"bad")` | `#VALUE!`. |
| `=FORECAST.ETS.STAT(A1:A6,B1:B6,8,8784)` and period 8785 | `1`, then `#NUM!`. |
| `=FORECAST.ETS.STAT(A1:A6,B1:B6,8,0,2,1)` | `#NUM!`. |
| `=FORECAST.ETS.STAT(A1:A6,B1:B6,8,0,1,8)` | `#NUM!`. |

For missing-grid limits, use ten intended evenly spaced slots with two, three and four omitted interior points. Predict that two and three are completed and four are rejected, provided the step recognizer establishes the original unit grid. Change omission positions without changing their count. This distinguishes the missing fraction from anchor recognition. `E:1696-1707`.

#### Horizon arithmetic and confidence

For the first two rows below, use the saved `D/stats-r10-hz2` history in A1:A16:

```
5,9,4,7,6,10,5,8,7,11,6,9,8,12,7,10
```

Set T1:T16 to `100+7*j` for `j=0…15`, ending at 205.

| Formula | Prediction |
|---|---|
| `=FORECAST.ETS(205+7*(2^31-1+7/16),A1:A16,T1:T16,3)` | Lower-plus-trend predicts `0x41bfd9a652635b6a`. Direct fractional evaluation predicts `0x41bfd9a652635b6b`. |
| `=FORECAST.ETS(205+7*(2^31-1+3/16),A1:A16,T1:T16,3)` | Lower-plus-trend predicts `0x41bfd9a652536e97`. Direct fractional evaluation predicts `0x41bfd9a652536e98`. |
| `=FORECAST.ETS(6+2^31-2+3/8,A1:A6,B1:B6,0)` using the six-point history | Current endpoint interpolation predicts `0x41f0922a4581c368`. Lower-plus-trend predicts `0x41f0922a4581c369`. Establish whether the change applies before saturation. |
| `=FORECAST.ETS(6+2^31-0.5,A1:A6,B1:B6,0)` | `0x41f0922a45a70c47`. |
| `=FORECAST.ETS(6+2^31,A1:A6,B1:B6,0)` | `#NUM!`. |
| `=FORECAST.ETS.CONFINT(6+2^31-0.5,A1:A6,B1:B6,0.95,0)` | `#NUM!`, because the interval needs the next integer variance. |
| `=FORECAST.ETS.CONFINT(6+2^30+0.25,A1:A6,B1:B6,0.95,0)` | Approximately `28525145129.96561`. At fractions `.5` and `.75`, predict approximately `2752820.7084275507` and `0`. `E:2776-2783`. |
| `=FORECAST.ETS.CONFINT(5.5,A1:A6,B1:B6,0.95,0)` | `0`. At 6, `#NUM!`. |
| `=FORECAST.ETS.CONFINT(7,A1:A6,B1:B6,0,0)` | `0`. |
| `=FORECAST.ETS.CONFINT(7,A1:A6,B1:B6,1,0)` | `#NUM!`. At `1-2^-53`, predict the fitted one-step standard deviation from the `z=1` fallback. |
| `=FORECAST.ETS(6+2^-10,A1:A6,B1:B6,0)` | Same word as the last timestamp. `2^-9` should interpolate. Test both signs. |

#### Seasonality and model identification

| Formula or construction | Prediction |
|---|---|
| `=FORECAST.ETS.SEASONALITY(2^10*A1:A62,SEQUENCE(62))` on `D/stats-r13-v1a1` | `6`. |
| `=FORECAST.ETS.SEASONALITY(2^-10*D1:D68,SEQUENCE(68))` on the same layout | `11`. |
| `=FORECAST.ETS.SEASONALITY(A1:A62+1000,SEQUENCE(62))` | Predict `6`. |
| `=FORECAST.ETS.SEASONALITY(A1:A62+SEQUENCE(62)*2,SEQUENCE(62))` | Predict `6` if detrending removes the added linear component before all selection stages. |
| `=FORECAST.ETS.SEASONALITY(SEQUENCE(32)*0+7,SEQUENCE(32))` | `0`. |
| `=FORECAST.ETS.SEASONALITY(3*SEQUENCE(32)+7,SEQUENCE(32))` | `0`. |
| `=FORECAST.ETS.SEASONALITY((-1)^SEQUENCE(4),SEQUENCE(4))` | `0` at four points. |
| `=FORECAST.ETS.SEASONALITY((-1)^SEQUENCE(10),SEQUENCE(10))` | Predict `2`. Repeat for lengths 5–11 to locate the short-history transition. |
| `=FORECAST.ETS.SEASONALITY(SIN(2*PI()*SEQUENCE(60)/6),SEQUENCE(60))` | Predict `6`. |
| `=FORECAST.ETS.SEASONALITY(SIN(2*PI()*SEQUENCE(66)/11),SEQUENCE(66))` | Predict `11`. |
| `=LET(t,SEQUENCE(88),FORECAST.ETS.SEASONALITY(SIN(2*PI()*t/11)+0.25*SIN(4*PI()*t/11),t))` | Predict `11`. Increase the multiplier through `.5`, `1`, `2`, `4` to locate the harmonic transition. |
| `=LET(t,SEQUENCE(104),FORECAST.ETS.SEASONALITY(SIN(2*PI()*t/13)+0.25*SIN(4*PI()*t/13),t))` | Predict `13`. The same general selection rule should transfer from eleven. |
| `=FORECAST.ETS.STAT({5;9;4;7;6},{1;2;3;4;5},3,3)` | `2^-52` because five points cannot admit period three. |
| `=FORECAST.ETS.STAT({5;9;4;7;6;10},{1;2;3;4;5;6},3,3)` | Predict a seasonal-grid gamma, distinct from `2^-52`. |
| `=FORECAST.ETS.STAT(A1:A6,B1:B6,9)` | `#NUM!`. |

For the detector research, use frequencies centered on and just either side of half-bin boundaries. Cross lengths 9/10/11, 19/20/21 and 29/30/31, and periods 3–19. Repeat selected histories with a cyclic shift, reversal, a constant offset, a linear drift and power-of-two scaling. These transformations are the quickest way to distinguish a spectral normalization fault, tapering, a lag-window boundary and raw-amplitude tie breaking.

---

## 5. GEOMEAN

### Current calculation

`C/statistics.rs:384-410`, `P/excel_numeric/x87_chains.rs:734-811`.

The wrapper rejects empty, nonpositive and sufficiently tiny inputs. It then returns the input directly if every input is identical.

The general kernel separates each input into a binary significand and signed exponent field. Each significand product is stored from x87. The exponents are accumulated separately. The combined exponent is divided by the count toward zero, leaving a remainder in the reduced product.

The kernel then takes a logarithm, multiplies by the stored reciprocal of the count, exponentiates and restores the whole exponent. Positive remainders exceeding the normal exponent field use extended scaling. Negative remainders can wrap the eleven-bit exponent field.

This is a **scaled-product geometric mean with a logarithmic root**. The unusual exponent-field behavior is supported by recorded Excel answers.

### Known errors by cause

#### A. Equal-input shortcut bypasses product overflow — certain

`K:734-735`, `C/statistics.rs:393-399`, `P/excel_numeric/x87_chains.rs:746-767`.

Excel returns `#NUM!` for 2400 equal values of `.7` and for 2400 equal values of `1.5`. The general kernel's comments already describe these controls, but the wrapper never reaches it.

The smallest repair is to check the stored significand product before concluding that the answer is the common input. Preserve exact equality for the successful cases, including subnormal inputs that Excel returns unchanged.

#### B. Exceptional operands enter the significand decomposition

`K:738-748`, `C/statistics.rs:386-409`, `P/excel_numeric/x87_chains.rs:758-765,793-796`.

The recorded outcomes are `#NUM!`. The equal-input shortcut can publish the exceptional value, while the bit decomposition can reinterpret it as a finite significand and exponent.

The kernel must establish that the operand is eligible for this decomposition. A test involving the result of the root operation is separate, because Excel can itself produce a nonfinite result through the documented exponent-field path.

#### C. Three root-chain last-bit differences — unresolved

`K:733,736-737`, `T/f1_stats.rs:6607-6665`.

| Input composition | Excel | Current |
|---|---|---|
| 1024 twos and one one | `3ffffa764c8648e7` | `3ffffa764c8648e6` |
| 1023 twos and 3077 ones | `3ff305587bc78378` | `3ff305587bc78377` |
| 1025 twos and one one | `3ffffa77ae23b36b` | `3ffffa77ae23b36c` |

Every significand in these examples is one, so the stored significand accumulation has no rounding ambiguity. Both ordinary and extended exponent ranges are affected.

I also checked the 4100-element case using higher-precision arithmetic around the current rounded exponential argument. Perturbing that argument by a few neighboring words does not readily explain the required output. This supports investigating the internal root and exponential evaluation, including its range reduction.

The likely replacement is an Excel-specific x87 root chain. The candidate operations to distinguish are:

- FYL2X with a natural-log constant versus a base-two logarithm.
- Stored reciprocal multiplication versus direct division.
- A stored logarithm versus an extended logarithm retained through the division.
- Exponentiation through a natural-exponential reduction versus direct base-two fractional exponentiation.

The inherited root theory in `docs/research/last-bit-guide.md:188-197` should be tested against the newer scaled-product evidence in the current source.

Do not change the exponent-wrap behavior to conventional floating-point normalization. `T/f1_stats.rs:6627-6643` records pathological but reproducible results.

### GEOMEAN Excel questions

| Formula | Prediction |
|---|---|
| `=GEOMEAN(IF(SEQUENCE(1750)>0,1.5))` | `1.5`. |
| Same with 1751 observations | `#NUM!` from `1.5^1751` exceeding the significand-product range. |
| `=GEOMEAN(IF(SEQUENCE(2109)>0,0.7))` | `.7`. |
| Same with 2110 observations | `#NUM!`, since `.7` has significand `1.4`. |
| `=GEOMEAN(IF(SEQUENCE(2400)>0,2))` | Exactly `2`. The significand product stays one. |
| `=GEOMEAN(IF(SEQUENCE(2400)>0,0.25))` | Exactly `.25`. |
| `=GEOMEAN(IF(SEQUENCE(4100)<=1023,2,1))` | `0x3ff305587bc78378`. |
| `=GEOMEAN(IF(SEQUENCE(4100)=1,2^1023,1))` | Predict the same word. The exponent sum and count are unchanged. |
| `=GEOMEAN(IF(SEQUENCE(1025)<=2,2^512,1))` | Predict `0x3ffffa764c8648e7`. |
| `=GEOMEAN(IF(SEQUENCE(1026)<=5,2^205,1))` | Predict `0x3ffffa77ae23b36b`. |
| `=GEOMEAN(IF(SEQUENCE(1025)<=1023,0.5,1))` | `0`. |
| `=GEOMEAN(IF(SEQUENCE(1100)<=1024,0.5,1))` | `1`. |
| `=GEOMEAN(1.5*2^-1022-2^-1022,1)` | `0x1ffbb67ae8584cab`, testing the field-zero implicit significand. |
| `=GEOMEAN((1+2^-40)*2^-1022-2^-1022,1)` | `#NUM!` from the high-word domain test. |
| `=GEOMEAN(0,1)` and `=GEOMEAN(-1,1)` | `#NUM!`. |
| `=GEOMEAN(1E300,1E300)` | Exactly `1E300`. |
| `=GEOMEAN(2,#N/A,0)` | Predict `#N/A` from the direct-error phase. |

The first two adjacent-count pairs are fresh predictions derived from the significand model. They should be asked before implementing the equal-input correction.

---

## 6. INFO

**Current calculation.** `C/host_facts.rs:325-383`, `S/call.rs:226-227`.

INFO matches untrimmed type text case-insensitively. `numfile` calls the host's sheet count. `origin` derives the calling sheet's top-left visible cell. `recalc` reads calculation mode. Directory, OS version, release and system come from application facts. The obsolete memory queries return `#N/A`.

**Known wrong answers.** `K:817-821`.

Four rows show Excel counting four sheets where the engine counts one, or a difference of three relative to `SHEETS()`. The directory case is an absent host fact.

**Likely Excel rule.** Count worksheets across the open Excel application session, including hidden worksheets and excluding chart sheets. The existing comments establish the latter two distinctions. The additional application scope is strongly suggested by the recorded `INFO("numfile")-SHEETS()` result.

**Smallest design.** Add an explicit application worksheet count to the host facts. Keep the workbook-local sheet count for workbook-local functions. Use the application's current directory fact without falling back to a hard-coded directory or the formula engine process's working directory.

I found no suspicious numeric constants or lookup exceptions here.

### Excel questions

| Formula and controlled session | Prediction |
|---|---|
| `=INFO("numfile")-SHEETS()` in the sole open workbook | Zero if all of its sheets are worksheets. |
| Open another workbook containing two worksheets | The preceding difference increases by two. |
| Hide one of those worksheets | No change. |
| Add a chart sheet to the other workbook | No change. |
| Close that workbook | Return to the initial value. |
| `=INFO("directory")` after changing the current folder through Excel's public interface | The new current directory, including Excel's trailing separator convention. |
| `=INFO("NuMfIlE")` | Same count as lowercase. |
| `=INFO("numfile ")` | `#VALUE!`. |
| `=INFO("memavail")` | `#N/A`. |
| `=INFO("origin")` with the visible origin at C5 | `$A:$C$5`. |
| `=INFO("recalc")` in automatic-except-tables mode | `Automatic`. |

The last four controls are supported by `C/host_facts.rs:325-383`.

---

## 7. CUBE functions

### Current calculation and individual assessment

All seven are in `C/cube_functions.rs`. The embedded data model is implemented by `S/cube.rs`.

| Function | Current calculation |
|---|---|
| CUBEMEMBER | Resolves a member or tuple, checks hierarchy compatibility, chooses a caption and returns a held cube value. `C/cube_functions.rs:196-235`. |
| CUBEVALUE | Resolves the measure and filters and evaluates the model aggregation. `C/cube_functions.rs:244-284`, `S/cube.rs:613-667,786-916`. |
| CUBESET | Resolves a set expression, applies the requested sort and returns a captioned held set. `C/cube_functions.rs:287-329`, `S/cube.rs:373-410,530-560`. |
| CUBESETCOUNT | Returns the cardinality of a held set. A held member gives `#VALUE!`, an ordinary value `#N/A`. `C/cube_functions.rs:332-341`. |
| CUBERANKEDMEMBER | Resolves a held set or textual set, reads a one-based rank, chooses the corresponding tuple and caption. `C/cube_functions.rs:344-374`. |
| CUBEMEMBERPROPERTY | Checks the connection and returns `#N/A` for the supported embedded model. `C/cube_functions.rs:376-392`. |
| CUBEKPIMEMBER | Checks properties 1–6 and whether the name resolves to a measure. Valid possible KPIs are refused because the model lacks their metadata. `C/cube_functions.rs:395-414`. |

The connection dispatcher refuses unsupported external OLAP connections. `C/cube_functions.rs:46-66`. These refusals are genuine missing capability.

### Known wrong answers — premature evaluation of held expressions

**Certain.** All seven rows in `K:167-177`.

`C/cube_functions.rs:139-174` identifies per-cell arguments from the catalogue and defers references and callables in member or set expression slots. A one-element array is not classified as held there. It is unpacked by `single`, exposing its `#DIV/0!` before the connection is checked.

Excel keeps this array for later. An invalid connection therefore yields `#N/A`, unless a later directly supplied error takes precedence.

The smallest repair is to defer arrays alongside references and callables in the non-lifted expression positions. Use the catalogue metadata at `A:746-767`. Preserve direct scalar errors and per-cell behavior.

This one change should address CUBEMEMBER, CUBESET and every relevant expression position in CUBEVALUE.

### Additional numerical problem in CUBEVALUE

`S/cube.rs:874-916`.

The model currently chooses a scaled-integer sum when all column values can be represented at one decimal scale below a limit of `1E9`. It uses a maximum of 15 decimal places and derives the scale from printed binary64 values.

The source explicitly says the boundary between `2E8` and `2E9` was not bisected. It also identifies a competing signed-32-bit hypothesis at `S/cube.rs:881-894`.

This is a **doubtful numerical threshold**. The smallest eventual design is to derive the stored representation from the model column's actual type and scale, or establish the precise scale-selection rule from controlled workbook refreshes.

The measured distinction between exact `0.3` and binary addition `0.30000000000000004` is useful. The use of a complete-column decision even when the query selects only a slice is important to preserve.

### Other special-casing

- The KPI property range and CUBESET sort numbers are meaningful interface constants.
- Returning `#N/A` for every property on the supported embedded model has direct support in `C/cube_functions.rs:376-392` and `L:317`.
- `CUBERANKEDMEMBER` and `CUBEKPIMEMBER` need valid-model coverage beyond invalid connection tests. I found no specific fitted rank or KPI result.
- The general MDX and external-provider domains remain incomplete. A complete implementation of those domains requires more model capabilities than the present worksheet wrappers provide.

### CUBE Excel questions

| Formula | Prediction |
|---|---|
| `=CUBEMEMBER("bad",{#DIV/0!},"c")` | `#N/A`. |
| `=CUBEMEMBER("bad",{#DIV/0!},#NAME?)` | `#NAME?`. |
| `=CUBEMEMBER("bad",#DIV/0!,"c")` | `#DIV/0!`. |
| `=CUBESET("bad",{#DIV/0!})` | `#N/A`. |
| `=CUBESET("bad",{#DIV/0!},#NAME?)` | `#NAME?`. |
| `=CUBEVALUE("bad","m",{#DIV/0!})` | `#N/A`. |
| `=CUBEVALUE("bad",{#DIV/0!},#NAME?)` | `#NAME?`. |
| `=CUBEVALUE("bad",VSTACK(#DIV/0!))` | Predict `#N/A`. Tests a computed singleton array. |
| `=CUBEVALUE("bad",VSTACK(#DIV/0!,#N/A))` | Predict `#N/A` from connection failure. |
| `=CUBERANKEDMEMBER("bad",LAMBDA(x,x),1,#DIV/0!)` | `#VALUE!`. |
| `=CUBEKPIMEMBER("bad","k","200%",#DIV/0!)` | `#DIV/0!`. |
| `=CUBESETCOUNT("ordinary")` | `#N/A`. |
| `=CUBESETCOUNT(#DIV/0!)` | `#DIV/0!`. |

The direct-error and callable controls are documented at `C/cube_functions.rs:118-138` and `T/f1_stats.rs:1395-1430`.

For valid-model tests, create an embedded model with table `Sales`, member column `Region`, numeric column `Amount` and measure `[Measures].[Total]`. Use the existing working model's actual unique-name syntax.

```
=CUBEVALUE("ThisWorkbookDataModel","[Measures].[Total]","[Sales].[Region].&[East]")
```

Refresh this model under these controlled changes.

| Column contents | Prediction under current `1E9` rule | Competing prediction |
|---|---|---|
| East `.1,.2`, unselected West `1.500000001` | Binary `0.30000000000000004` | Exact `.3` under the signed-32-bit per-value-and-sum hypothesis. |
| East `.1,.2` repeated eight times, unselected West `.000000001` | Exact `2.4` | Row-ordered binary sum if the scaled selected sum exceeding `2^31` forces binary storage. |
| East `.1,.2`, West `.999999999` | Exact `.3` | Exact `.3` under either hypothesis. |
| East `.1,.2`, West `2.147483649` | Binary sum | Binary sum under either hypothesis. |

Also test a set with duplicate members, ranks 0/1/count/count+1, sort orders 0–6, a blank caption, an empty set, a member supplied to CUBESETCOUNT and a real KPI-bearing measure. The embedded-model property and KPI cases cannot be closed by invalid-connection probes alone.

---

## 8. EUROCONVERT

**Current calculation.** `C/euro_tools.rs:1-40,59-85,92-141,281-391`.

The function is available through the loaded Euro Currency Tools add-in. The conversion table contains EUR plus seventeen national currencies and their fixed rates and publication precision.

Source and target identity returns the amount unchanged. Otherwise conversion from a national currency divides by the source rate and rounds the quotient to at most 19 decimal places, retaining 15 significant digits. Optional triangulation precision applies at this stage. The euro amount is multiplied by the target rate and, unless full precision was requested, rounded to the target currency's places.

Triangulation precision is rounded to the nearest integer with ties to even, checked as a signed 16-bit value and required to be at least three. Amount rounding uses the separate decimal publication route in `C/rounding.rs:329-336`.

**Special-casing audit.**

- The currency table is required fixed data.
- The 19-place quotient rule deserves additional independent last-bit controls. There is a coherent decimal-rounding explanation for it.
- Giving zero when the add-in's rounded amount exceeds binary64 is measured. `C/euro_tools.rs:374-385`.
- The source explicitly marks host locales outside en-ZA, returned subnormal behavior and raised status as incompletely measured. `C/euro_tools.rs:25-40`.

**Known wrong answers.** No EUROCONVERT group appears in `K`. `L:614` carries an earlier rework assessment. I found no present evidence requiring a new conversion algorithm.

### Excel questions

Run these with the add-in actually loaded.

| Formula | Prediction |
|---|---|
| `=EUROCONVERT(1000,"DEM","EUR")` | `511.29`. |
| `=EUROCONVERT(-1000,"DEM","EUR")` | `-511.29`. |
| `=EUROCONVERT(6,"EUR","GRD")` | `2045`. |
| `=EUROCONVERT(1.23456789,"DEM","DEM")` | Unchanged `1.23456789`. |
| `=EUROCONVERT(1,"dem","eur",TRUE)` | The full rounded euro quotient `1/1.95583` under the add-in's 15-digit publication. |
| `=EUROCONVERT(1," DEM","EUR")` | `#VALUE!`. |
| `=EUROCONVERT(1,"EUR","HRK")` | `#VALUE!` for the measured add-in's currency table. |
| `=EUROCONVERT(1000,"DEM","FRF",TRUE,2.5)` | `#VALUE!`, because 2.5 rounds to two. |
| Same with precision `3.5` | Identical to precision 4. |
| Same with precision `32767.5` | `#NUM!`. |
| `=EUROCONVERT(TRUE,"EUR","EUR")` | Predict `-1` under the add-in's logical amount convention. |
| `=EUROCONVERT(1E308,"EUR","ITL",TRUE)` | `#NUM!`. With full precision false, predict zero. |
| `=EUROCONVERT(1E-300,"DEM","EUR",TRUE)` | Predict zero due to the quotient's decimal-place limit. |
| `=EUROCONVERT(#N/A,"EUR","DEM")` | `#VALUE!` under the add-in's single-value convention. |

The first and third controls appear in `T/witnesses/call.rs:1520-1546`. Repeat numeric text with decimal and grouping separators under two known host locales. The recorded en-ZA behavior is insufficient to infer every locale.

---

## 9. DSUM, DSTDEVP and DVARP

### Current calculation

`C/database.rs:151-208,239-332,519-522,556-627,659-672`.

The database functions resolve fields and criteria, evaluate criteria per record, combine conditions in each criteria row with AND and distinct criteria rows with OR, and collect matching values. Formula criteria have shared floating-point status behavior.

- **DSUM** accumulates eligible numbers in record order through the worksheet addition operation. `C/database.rs:619-627`.
- **DVARP** calls the population variance kernel.
- **DSTDEVP** takes the staged square root of the same population variance.

The variance implementation at `P/variance_common.rs:14-92` calculates stored `S=sum(x)` and `Q=sum(store(x*x))`. Its first population estimate is `(n*Q-S*S)/(n*n)`. Nonfinite raw moments fail before centering. A second pass uses the stored mean if `(S*S/n)/Q > .99` or `variance*1000 <= ABS(mean)`. The centered squares are individually stored and underflowed squares are zeroed.

These two numerical thresholds have scalar boundary evidence at `P/variance_common.rs:61-66`. Their transfer to range-based database values needs independent checks.

### Known wrong answers by cause

#### A. Nested criteria and floating-point-status ownership

`K:191-203`, `C/database.rs:239-332,556-609`, `S/float_status.rs:418-484`.

The recorded DSUM failures fall into three useful groups.

| Recorded rows | Observed failure | Likely cause |
|---|---|---|
| `K:191` | Excel 24, DNA Calc 4 | A nested database operation changes the status available to subsequent criteria. |
| `K:192-193,200-202` | Refusals for other functions called inside a criterion | The nested operation has no measured criterion-status classification. |
| `K:194-199,203` | Answers 4 or 2 instead of zero or 24 | Likely criterion state or record-selection ordering. The printed formulas alone do not establish the complete layouts. |

`Earlier/B09-bonds.md:165-173,212` provides a concrete nested criterion worth reproducing. `Earlier/B16-bonds.md:214-224` identifies calls to IMPORTCSV and IMPORTTEXT. The function identifiers are consistent with `A:737-742,789-796`.

The earlier readings are useful reconstruction instructions. I have not independently verified every original worksheet cell behind the abbreviated rows.

**Smallest design.** Model the criterion's incoming and outgoing floating-point status on each invocation, including nested calls. Determine whether each nested operation preserves, consumes or replaces it. Keep the existing predicate and accumulation algorithm until an ordinary criterion-selection failure is demonstrated.

#### B. Population singleton fast path

`K:184-188,206-211`, `C/database.rs:592-609`.

The current raised-status branch returns zero for exactly one selected number in DVARP and DSTDEVP. The recorded failures expect `#NUM!`.

However, `C/database.rs:595-602` cites direct controls where the raised-status singleton shortcut does give zero, including a selected `1E200`, whose square would overflow under normal variance calculation.

Changing every singleton to `#NUM!` would lose those controls.

**Likely rule.** The result depends on whether the criterion left a status raised at the point the aggregate consumes it, and whether an arithmetic operation has already consumed or replaced that status. Determine that state first. Then retain the normal variance kernel, which already rejects a singleton whose square overflows.

Confidence is high about the conflicting branch and medium about the required state transition.

### Database Excel questions

Use a database with headers `K,V`, keys 1–5 and values `2,3,5,7,11`. Put the header `K` in D1 and individual literal criteria in D2. For formula criteria use a header different from both database field names.

| Formula or criterion | Prediction |
|---|---|
| D2 `<=2`, `=DSUM(A1:B6,"V",D1:D2)` | `5`. |
| D2 `<=2`, `=DVARP(A1:B6,"V",D1:D2)` | `.25`. |
| D2 `<=2`, `=DSTDEVP(A1:B6,"V",D1:D2)` | `.5`. |
| D2 `1`, population variance and standard deviation | Both zero for selected ordinary value 2. |
| D2 `99`, all three functions | DSUM zero, DVARP and DSTDEVP `#DIV/0!`. |
| Change the selected value to `1E200` and use literal criterion `1` | Both population functions `#NUM!` from raw-square overflow. |
| Selected single value `2^511` and then `2^512` | Predict zero, then `#NUM!`. |
| Selected values `1.4E-154,-1.4E-154` | Predict zero from the underflowed squares. |
| Selected values `1000000000001,1000000000002` | Predict `.25` and `.5` from the centered pass. |
| Put `#N/A` in an unselected value, then select it | Initially unchanged result, then `#N/A`. |

For the status investigation, reproduce the earlier B09 layout exactly and keep its own original values. In particular, use the following formula criterion from `Earlier/B09-bonds.md:169`.

```
=IF(A2=1,ROUND(8E+307*2,-308),
 IF(A2=2,ISERROR(DSUM($A$1:$B$6,"V",$J$1:$J$2)),
 IF(A2=3,ROUND(5,0)=5,FALSE)))
```

The recorded outer DSUM result is 24. Replace the nested DSUM successively with `SUM(1,2)`, `ROUND(5,0)`, `DVARP(...)`, and `IFERROR(1/0,0)`. Predict that an operation consuming the status allows the following checked ROUND to succeed. A passing operation leaves it observable.

Repeat this construction with no selected record, one ordinary value, one huge value and two ordinary values. Those four cases distinguish aggregate arithmetic from criterion-state handling.

---

## 10. Complex functions

### Shared parsing and formatting

`C/engineering.rs:69-112,140-181,259-289`, `X:705-798,824-895`, `S/kernel.rs:198-220`, `S/value_text.rs:21-26,877-883`.

The complex functions share numeric and complex-text parsing. The ordinary syntax includes real values, imaginary components, and `i` or `j` suffixes. Other numeric text may pass through host-aware interpretation. Complex-valued answers are published as text, with Excel-style significant digits and suffix rules.

The important recorded observation is that slash-separated text can be a date in Excel's host context. The reviewed controls use the en-ZA context, year 2026 and the 1900 date system. `T/f1_engineering.rs:3351-3388`, `T/witnesses/call.rs:229-271`.

### Individual calculations and fitted conditions

| Function | Algorithm | Special-casing assessment |
|---|---|---|
| IMSUM | Walks operands in order, parses each, enforces consistent suffixes and adds real and imaginary components using stored x87 additions. Overflow can produce different errors depending on whether the incoming operand was text. `C/engineering.rs:259-289,417-425`. | The error distinction is measured. No fitted arithmetic found. |
| IMREAL | Returns the normalized real component, preserving eligible subnormal results. `C/engineering.rs:162-181,360`. | No fitted arithmetic found. |
| IMARGUMENT | Computes the stored imaginary/real ratio and an arctangent with quadrant adjustment. A zero-divisor real part selects the imaginary axis or `#DIV/0!`. `X:26-31,169-196`. | The axis and ratio overflow rules have direct support. |
| IMLOG10 | Computes the complex natural logarithm, then scales its components by the logarithm conversion constant. On an axis it uses the magnitude directly. Off-axis it stores both squares, their sum and the square root. `X:226-266`, `C/engineering.rs:379`. | The axis distinction and unscaled squares are supported by deliberate numerical controls. |
| IMCOS | Computes circular sine/cosine and forms hyperbolic parts from `EXP(y)` and its stored reciprocal. Returns `cos(x)*cosh(y)-i*sin(x)*sinh(y)`. `C/engineering.rs:148-159,362`, `X:295-312`. | The real cutoff `2^27-1` and exponential range are measured. |
| IMTAN | Checks the asymmetric imaginary limits first. Uses the real tangent on the real axis. Otherwise computes a double-angle quotient with denominator stored as `(cosh(2y)+1)-2*sin(x)^2`. `X:313-352,677-703`, `C/engineering.rs:389`. | The strict `354.5` and `-354` limits and hyperbolic branch points are unusual but supported by independent probes. |

The engineering real-domain limits also appear in `P/real_policy.rs:6,132-162`.

The `IMLOG10` modulus computation is deliberately vulnerable to overflow of individual squares. Replacing it with a scaled `hypot` would disagree with recorded Excel behavior. The source records extensive distinguishing probes at `X:230-236`.

The stored square and product order for IMTAN has additional evidence at `X:333-341`, including cases separating ordinary binary64 from the staged x87 operations.

### Known wrong answers by cause

#### A. Date-like numeric text lacks the correct host context

**High confidence.** `K:771-782,787,790-791`.

All these rows contain slash-separated text. They do not establish an error in complex trigonometry.

| Function and input | Recorded Excel answer | Interpretation |
|---|---|---|
| `IMARGUMENT("2/5 ")` | `0` | Positive real date serial. |
| `IMCOS("5/4")` | `"-0.656604326206134"` | Cosine of the host-interpreted date serial. |
| `IMLOG10("44/2")` | `"4.20690679293086"` | Base-ten logarithm of serial 16103. |
| `IMREAL("2/4 ")` | `0x40e67d2000000000` | Serial 46057. |
| IMSUM containing `"5 /4"` | `"134263876-j"` | Serial 46146 contributes to the real sum. |
| `IMTAN("4/5")` | `"106.853080228628"` | Tangent of the interpreted serial. |

The smallest repair is to ensure the same date/number interpretation services reach actual formula evaluation, direct function tests and recorded bank replay. Inspect the existing fallback at `X:824-895` and the service context at `S/kernel.rs:198-220` before adding any parser.

This must use the workbook's host date and locale context. Hard-coding the recorded serials or the year 2026 would fail immediately under another evaluation date.

#### B. Nested GROUPBY results reach an unsupported IMSUM operand

`K:785-786`, `C/engineering.rs:69-112,248-251`, `C/kit.rs:865-869`.

Both recorded formulas expect `#VALUE!`, while the engine refuses the call. The common GROUPBY returns a nested/non-scalar result through the supplied lambda.

The likely repair is to recognize the unsupported cell shape at the complex operand boundary and publish the worksheet error. Determine whether the outer GROUPBY itself already produces an error before broadening the conversion.

### Complex Excel questions

| Formula | Prediction |
|---|---|
| `=IMREAL("2/4 ")` | 46057 in the recorded host context. |
| `=IMREAL("5/4")` | 46146 in that same context. |
| `=IMREAL("44/2")` | 16103. |
| `=IMCOS("5/4")` and `=IMCOS(IMREAL("5/4"))` | Identical text, `-0.656604326206134` in the recorded context. |
| `=IMTAN("4/5")` and `=IMTAN(IMREAL("4/5"))` | Identical text, `106.853080228628` in the recorded context. |
| `=IMLOG10("44/2")` | Text `4.20690679293086`. |
| `=IMARGUMENT("2/5 ")` | Zero. |
| `=IMSUM("1+2i","3-2i")` | Text `4`. |
| `=IMSUM("i","j")` | `#VALUE!`. |
| `=IMSUM("bad","j")` | `#NUM!`. |
| `=IMSUM(9E307,"9E307")` | `#VALUE!`. |
| `=IMSUM("9E307",9E307)` | `#NUM!`. |
| `=IMSUM(GROUPBY({1;2},{3;4},LAMBDA(x,x),0,0))` | `#VALUE!`. |
| `=IMARGUMENT(0)` | `#DIV/0!`. |
| `=IMARGUMENT("-1")` | Positive π. |
| `=IMARGUMENT("-i")` | `-PI()/2`. |
| `=IMARGUMENT("1e-300+1e10i")` | `#DIV/0!` from ratio overflow. |
| `=IMLOG10(0)` | `#NUM!`. |
| `=IMLOG10("1e-300")` | Approximately text `-300`. |
| `=IMLOG10("1e-300+1e-300i")` | `#NUM!`, because both stored squares vanish. |
| `=IMLOG10("1e200+1e200i")` | `#NUM!` from the overflowing squares. |
| `=IMLOG10("-1")` | Imaginary component approximately `1.36437635384184i`. |
| `=IMCOS(2^27-1)` | Finite complex text. |
| `=IMCOS(2^27-0.5)` | `#NUM!`. |
| `=IMCOS("0+709.7i")` and `=IMCOS("0+709.8i")` | Predict finite, then `#NUM!`. |
| `=IMCOS("0-708.4i")` | Predict `#NUM!` once the positive exponential becomes subnormal. |
| `=IMTAN("134217728+354.5i")` | `#NUM!` from the real limit. |
| `=IMTAN("134217728+354.5001i")` | Text `i`. |
| `=IMTAN("134217728-354i")` | `#NUM!`. |
| `=IMTAN("134217728-354.0001i")` | Text `-i`. |
| `=IMTAN("1+0.00005i")`, `=IMTAN("1+0.005i")`, `=IMTAN("1+10i")` | Finite. Ask the adjacent decimal values on either side to exercise the doubled-argument hyperbolic boundaries at `.0001`, `.01` and 20. |

The last group should be compared as text, including the suffix, suppressed unit coefficients and the final decimal digit. Numeric tolerance comparisons will miss publication errors.

---

## 11. Order of repair

Each step below can have an independent acceptance set and commit. The numerical changes require fresh Excel answers under the repository's evidence rules.

| Step | Repair | Independent acceptance condition |
|---|---|---|
| 1 | Add ordinary formula-status classification for RATE, VDB and XIRR. | All 13 corresponding status rows agree, including the later checked ROUND and error cases. Preserve existing criterion tests. |
| 2 | Defer singleton arrays in held CUBE expression slots. | All seven recorded bad-connection cases agree. Direct errors, callable parameters and lifted arguments retain their existing behavior. |
| 3 | Preserve the order of validation in LOGEST and GROWTH. | Existing nonpositive-before-text cases and frozen reverse-order, transposed and X-defect controls agree. No regression coefficient changes. |
| 4 | Repair the callable and full-spill regression paths. | Capture every output of the 64/65/66 predictor cases, plus rank, coefficient and padding selections. |
| 5 | Move GEOMEAN's equal-input return behind product eligibility. | Predicted adjacent product-overflow counts and short equal-input controls agree. Keep subnormal and exponent-wrap evidence. |
| 6 | Supply the complex functions' host context and resolve nested IMSUM shape errors. | Date-text answers agree with the same functions applied to the corresponding serials in two controlled contexts. Retain numerical complex-function controls. |
| 7 | Supply INFO's application-level count and directory. | Controlled workbook open, hide, chart and close operations produce the predicted count deltas. |
| 8 | Resolve database criterion-status transitions. | The nested DSUM case, IMPORTCSV/IMPORTTEXT/RANDARRAY criteria and the singleton population controls all agree in the same run. |
| 9 | Reconcile the financial boundary cases with the shared-reader lane. | Recheck ACCRINT, YIELD, XIRR and VDB later-error precedence and the existing financial solver bit controls. |
| 10 | Identify AMORDEGRC's fractional-period behavior and finish DB/VDB holdouts. | Stable public observations across independent sessions, or a retained counted refusal where the result remains indeterminate. |
| 11 | Repair ETS interior timestamp grouping. | The five reconstructed rows agree, along with new MAX, SUM, consecutive-unordered and first/last controls. |
| 12 | Resolve ETS anchor, duration and finite extreme endpoint behavior. | All `K:295-308,695` timeline cases categorized and verified. STAT 8 should isolate preparation from fitting. |
| 13 | Resolve the ETS fractional horizon arithmetic. | Both proposed discriminating words and the previous integer interval establish one operation sequence. Recheck all four existing misses and confidence limits. |
| 14 | Replace automatic ETS period selection. | Remove period-specific recovery rules. A frozen detector must improve unseen periods, harmonic mixtures, lengths and transformed histories, with all four functions evaluated. |
| 15 | Investigate GEOMEAN's shared root precision. | One arithmetic explanation for the three recorded words and previously unseen exponent/count combinations. Preserve every stored-product and exponent-field control. |
| 16 | Complete valid-model CUBE and loaded-add-in EUROCONVERT coverage. | Identify the scaled-sum boundary, real KPI/property behavior, decimal quotient rounding and locale behavior using suitable Excel hosts. |

For every numerical step, retain the original raw Excel word or text and the engine-computed result separately. In particular, a successful call that matches only the first spill cell does not establish agreement for the regression family. A typed refusal remains a failed case under the repository's honesty rules.

---

## 12. Function-by-function verdict

Here, **replace** means replacing a substantive numerical algorithm. **Rework** means a change to the existing design or execution path. **Check** means the current implementation has unresolved questions without sufficient evidence for a replacement. The special-casing column concerns fitted answer selection, excluding ordinary documented domain rules and numerical constants with convincing independent evidence.

| Function | Verdict | One-line reason | Special-casing |
|---|---|---|---|
| RATE | rework | Add formula-status handling and retain the measured secant solver. | none |
| XIRR | rework | Add status handling and settle invalid-guess precedence before pair traversal. | none |
| YIELD | check | Resolve exceptional-input boundary cases and retain the staged one-coupon and Newton paths. | doubtful |
| VDB | rework | Repair status handling and verify fractional remaining-life arithmetic. | doubtful |
| DB | check | Preserve the stored recurrence and power rules, complete the outstanding boundary questions. | none |
| AMORDEGRC | check | Identical fractional-period calls have contradictory recorded Excel answers. | doubtful |
| ACCRINT | check | Verify exceptional rate/par handling and later-error precedence without changing coupon arithmetic. | none |
| LINEST | check | Full wide-spill and flag behavior remains unresolved, QR has substantial supporting evidence. | doubtful |
| LOGEST | rework | Ordered logarithm-domain validation is lost in the current matrix-wide check. | doubtful |
| TREND | check | Inspect full wide results and flag-status handling before changing prediction arithmetic. | doubtful |
| GROWTH | rework | Fix observation order and callable-role handling, retain exponential-product prediction. | doubtful |
| FORECAST.ETS | rework | Repair timeline grouping and fractional horizon arithmetic, then consume the replacement detector. | clear |
| FORECAST.ETS.CONFINT | rework | Shares fitted timeline and detector logic, with additional extreme-variance controls to preserve. | clear |
| FORECAST.ETS.SEASONALITY | replace | Period-specific recovery and competing hill-selection rules fail across multiple harmonic families. | clear |
| FORECAST.ETS.STAT | rework | Fix timeline preparation and shared detection, preserve the measured statistic arithmetic. | clear |
| GEOMEAN | rework | The equal-input shortcut bypasses product overflow and three root-chain words remain unexplained. | clear |
| INFO | rework | Needs application-session worksheet count and current-directory facts. | none |
| CUBEMEMBER | rework | Defer error arrays in the held member-expression slot. | none |
| CUBEVALUE | rework | Defer expression arrays and identify the scaled-integer aggregation boundary. | doubtful |
| CUBESET | rework | Preserve singleton arrays through connection validation. | none |
| CUBESETCOUNT | leave | Existing held-value cardinality behavior agrees with the available checks. | none |
| CUBERANKEDMEMBER | check | Verify real-model rank, caption and set-expression semantics. | none |
| CUBEMEMBERPROPERTY | leave | Embedded-model `#N/A` behavior is supported within the currently implemented scope. | none |
| CUBEKPIMEMBER | check | Valid KPI metadata is absent from the model and remains a genuine capability gap. | none |
| EUROCONVERT | check | Fixed-rate conversion is coherent, while quotient precision and additional host contexts need validation. | none |
| DSUM | rework | Nested criterion calls do not have complete floating-point-status behavior. | doubtful |
| DSTDEVP | rework | The raised-status singleton shortcut conflicts with recorded population results. | doubtful |
| DVARP | rework | Resolve the same singleton and criterion-state conflict before changing variance arithmetic. | doubtful |
| IMSUM | rework | Supply date-text context and convert nested unsupported operand shapes to the appropriate error. | none |
| IMCOS | check | Recorded misses concern date-like text, with no demonstrated circular or hyperbolic kernel error. | none |
| IMTAN | check | Verify contextual parsing and preserve the measured asymmetric imaginary limits. | none |
| IMLOG10 | check | Verify contextual parsing and retain the staged off-axis modulus calculation. | none |
| IMREAL | check | Deliver the host date interpretation used by recorded Excel calculations. | none |
| IMARGUMENT | check | Resolve date-text context and preserve ratio, quadrant and axis behavior. | none |

**The main constraint on a complete repair is evidence.** The ETS detector, GEOMEAN root precision and AMORDEGRC fractional-period region each still admit multiple explanations or conflicting observations. The other findings are sufficiently localized to make independent repairs practical without disturbing the established numerical kernels.