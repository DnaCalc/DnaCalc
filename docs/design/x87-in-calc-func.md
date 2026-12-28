# x87 in CalcFunc

The default x86-64 build runs x87 wherever a kernel reaches the `Native` backend. A wasm32
build, an ARM build, and an x86-64 build with `soft-x87` run the same operation sequences
through the software x87. They preserve the extended intermediates and the locations of binary64
stores. For arithmetic steps this can reproduce double rounding. For a transcendental
instruction the software and hardware answers can differ, even after a binary64 store.
The selection is made at compile time in
`crates/calc-func/src/ported/excel_numeric/mod.rs` (`Fpu`, `Native`, and the backends below).

## Backends

Owner direction 2026-12-06 (dc-gj1cr.9): on x86-64 the engine runs the processor's own
instructions, always by default, so DNA Calc on a machine calculates the way Excel would on that
machine. The software vendor models are optional compatibility modes there and the only route on
wasm, ARM or a pure C build. The build chooses the default backend and a caller can choose a vendor
model for its calculations ("A choice at run time"), never by looking at the processor.

Two choices make a backend. Where the exactly specified operations run (add, subtract, multiply,
divide, square root, FRNDINT, FSCALE, FPREM1 and the stores) changes speed only: the hardware and
the software x87 give the same bits. Who answers the four instructions the manuals leave open
(F2XM1, FYL2X, FPATAN, FPTAN, reached through ten call sites) changes results in the last bit.

| Backend | Exactly specified operations | The four | Built with |
|---|---|---|---|
| `Hard` | hardware | the processor | x86-64, no feature: the default |
| `HybridAmd` | hardware | the software AMD model | x86-64, `x87-amd` |
| `HybridIntel` | hardware | the software Intel model | x86-64, `x87-intel` |
| `SoftAmd` | software | the software AMD model | every other target by default; x86-64 with `soft-x87` |
| `SoftIntel` | software | the software Intel model | `x87-intel` on another target, or with `soft-x87` |
| `Soft` | software | the exact value rounded once | not selectable: the reference the models are measured against |
| `Selected` | as the default's | the software model a call asks for, or the default's | every build: what the entry points run |
| `Counting<B>` | as `B` | as `B` | `x87-count` wraps `Selected` |

Windows on an ARM processor runs programs for Intel, and gives them x87 registers of 53 bits instead of 64: 1 + 2^-60
is 1 there, whatever the program asks for. `Hard` would then round too early and lose Excel's last bits. So on Windows the
first operation asks once (`keeps_64_bits`), and with 53 bits every operation is `SoftAmd`'s, or `SoftIntel`'s with
`x87-intel`, as in a program built for ARM; `Processor::This` is refused. Rosetta on a Mac keeps the 64 bits. CalcVBA
asks the same in `calcvba-eval`.

`x87-amd` decides when both vendor features are on. The browser build answers as AMD because
Excel's reference machine is AMD. `Counting` counts every operation per thread and records each
call of the four with its operands and result (`take_counts`, `take_four_calls`); dc-xado4 uses it
to tag the functions that reach the four and to attribute a difference between two classes to an
instruction call.

The models live in `soft87.rs` (`intel`, `amd`) and improve in place as the x87 atlas
(`docs/x87-atlas/`) learns each instruction. Each is labelled by rows equal of rows run, per host
class, never as exact before it is. State on 2026-12-28. The last two Intel rows cover
values outside Excel's chains. Exception flags remain with dc-r8tc9.

| Model | State |
|---|---|
| AMD F2XM1 | Solving for [three successive rounding midpoints](../x87-atlas/CLAIMS.md#amd-f2xm1-inner-sums-2026-12-28) exposed the last numerator coefficient. Lowering it by 38 steps reduced differences from 6 to 0 on 12 fresh inputs. |
| AMD, all four | On AMD-23-1, 0 of 154,132 [questions chosen to distinguish adjacent coefficients](../x87-atlas/CLAIMS.md#amd-coefficient-bounds-on-2026-12-28) differed across the four rounding modes. Each bound holds the other coefficients and the rounding rules fixed. The [review](../x87-atlas/CLAIMS.md#review-of-the-amd-models-2026-12-28) covers joint changes, reduced tangents and larger exponents. |
| Intel F2XM1 below 1/4 | Separate odd and even series. On 4,194,304 fresh inputs with magnitudes from 1/32 to 1/4, 19,861 rows differed before and 0 after, counting all three roundings together (seed `0x4a271`, [measurements](../x87-atlas/CLAIMS.md#the-intel-model-of-f2xm1-dc-gj1cr4)) |
| Intel F2XM1 below 1/4, further probes | Refining the coefficients reduced differences from 5 to 0 on 16,777,216 fresh inputs and from 3,119 to 0 on 81,674 inputs near rounding midpoints ([measurements](../x87-atlas/CLAIMS.md#refining-the-small-exponential-coefficients-2026-12-27)) |
| Intel F2XM1 small inner sums | Changing the coefficients of powers 10 through 12 reduced differences from 3 to 0 on 31 fresh crossings. Solving [four simultaneous crossings](../x87-atlas/CLAIMS.md#intel-f2xm1-small-inner-sums-2026-12-27) pinned the twelfth power four steps lower. This resolved two differences on five further inputs. |
| Intel F2XM1 from 1/4 to 1 | Round after adding the even terms and again after the odd terms. On 4,194,304 fresh inputs, 28,444 rows differed before and 0 after across three roundings (seed `0x4a272`, [measurements](../x87-atlas/CLAIMS.md#table-correction-on-intel-6-60-2026-12-27)) |
| Intel F2XM1 table coefficients | Two successive rounding midpoints narrow both even coefficients. On 94,810 fresh inputs chosen near these midpoints, 2,684 differed before and 0 after across four rounding modes. On 4,194,304 mixed inputs 0 differed before or after ([measurements](../x87-atlas/CLAIMS.md#intel-f2xm1-even-table-terms-2026-12-27)) |
| Intel F2XM1 endpoints | Directed rounding now agrees at both -1 and 1. Of 138 signed powers of two through 1, 2 differed before and 0 after ([measurements](../x87-atlas/CLAIMS.md#the-intel-model-of-f2xm1-dc-gj1cr4)) |
| Intel FPTAN | Integer reduction now reaches 2^63. Directed rounding fixed all 802 power-of-two remainders tested. Rounding inside the polynomials reduced differences from 117 to 0 on 7,340,032 fresh inputs across three roundings, including 1,048,576 in the top binade ([measurements](../x87-atlas/CLAIMS.md#rounding-inside-the-trigonometric-polynomials-2026-12-27)) |
| Intel small sine and cosine | The [split and paired series](../x87-atlas/CLAIMS.md#intel-small-sine-and-cosine-crossings-2026-12-27) constrain the same coefficients. Across 176 new crossings, differences went from 9 to 0 on FPTAN, 22 to 0 on FSIN, 34 to 0 on FCOS and 9 to 0 on FSINCOS. Further crossings narrowed the last two terms of each series to individual grid points. On 34 new inputs FSIN differences fell from 6 to 0 and FCOS from 7 to 0. |
| Intel table cosine | Two higher terms changed. On 345 fresh inputs near [successive rounding midpoints](../x87-atlas/CLAIMS.md#intel-table-cosine-crossings-2026-12-27), differences fell from 77 to 0 for FPTAN, 33 to 0 for FSIN, 27 to 0 for FCOS and 60 to 0 for FSINCOS. Three simultaneous midpoints pinned the last coefficient, closing a later regression in FPTAN, FSIN and FSINCOS at the same absolute displacement. |
| Intel table sine | The [last sine term](../x87-atlas/CLAIMS.md#intel-table-sine-crossings-2026-12-28) is constrained on both sides. On 23 new inputs differences fell from 8 to 0 for FPTAN, 6 to 0 for FSIN, 2 to 0 for FCOS and 8 to 0 for FSINCOS. |
| Intel FPATAN | The direct and table paths now form the cube separately and round within the even and odd polynomials. On 8,388,608 fresh rows, 1,161 differed before and 0 after across three roundings ([measurements](../x87-atlas/CLAIMS.md#rounding-inside-the-arctangent-polynomials-2026-12-27)) |
| Intel FPATAN inner cuts | [Both paths](../x87-atlas/CLAIMS.md#intel-fpatan-inner-cuts-2026-12-27) cut the fourth power. Only the table path rounds the odd sum. Differences fell from 16 to 0 on 192 fresh table inputs and from 14 to 0 on 120 direct inputs, including reflections and neighbours. The [direct inner sums](../x87-atlas/CLAIMS.md#intel-direct-fpatan-inner-sums-2026-12-28) constrain the last three coefficients. Correcting them resolved the review pairs and all 16 differences on 216 further inputs. A further change to the last table term resolved 12 differences on 288 new inputs. |
| Intel FPATAN boundaries | Choose the lower centre at a tie and keep the last bits in sums with pi and pi/2. Of 1,572,864 fresh rows, 32,929 differed before and 0 after across three roundings ([measurements](../x87-atlas/CLAIMS.md#arctangent-boundaries-on-intel-6-60-2026-12-27)) |
| Intel, nine CalcFunc call shapes | On INTEL-6-60, 0 of 1,048,576 fresh inputs differed per shape and rounding mode (nearest, down and up), seed `0x2726abcd`. The three FYL2X shapes were unchanged ([map](../x87-atlas/CLAIMS.md#intel-call-shapes-on-2026-12-27)) |
| Intel FYL2X near one | Probes for FYL2XP1 exposed 69 FYL2X differences. On 9,972 fresh inputs selected near rounding midpoints, 954 differed before and 0 after. On the wider distribution 0 of 8,388,608 differed before or after ([measurements](../x87-atlas/CLAIMS.md#the-near-one-fourth-power-on-intel-6-60-2026-12-27)) |
| Intel FSINCOS | Outside Excel's chains. Both results agreed across three roundings on 2,097,152 fresh inputs ([measurements](../x87-atlas/CLAIMS.md#intel-fsincos-dc-gj1cr8)) |
| Intel FSIN and FCOS | Outside Excel's chains. Each instruction gave 0 differences on 4,194,304 fresh inputs across three roundings. They can differ from FSINCOS for small reduced angles ([measurements](../x87-atlas/CLAIMS.md#intel-fsin-and-fcos-dc-gj1cr8)) |
| Intel FYL2XP1 | Outside Excel's chains. A separate reduction feeds the FYL2X series. On 4,456,448 fresh inputs, 898,754 differed before and 0 after across three roundings ([measurements](../x87-atlas/CLAIMS.md#intel-fyl2xp1-dc-gj1cr8)) |
| Intel, all eight instructions | A final independent sample gave 0 differences on 8,388,608 inputs across three roundings, covering both FSINCOS results (seed `0x27e185b`, [measurements](../x87-atlas/CLAIMS.md#combined-intel-checks-on-2026-12-27)) |
| Intel at the extended exponent limits | On 786,432 fresh inputs near underflow and overflow, 585,948 differed before and 0 after across three roundings ([measurements](../x87-atlas/CLAIMS.md#intel-results-at-the-extended-exponent-limits-2026-12-27)) |
| Intel special operands | The atlas canary now has 0 differences on 35,352 modelled special cases across the eight instructions, including both FSINCOS results ([measurements](../x87-atlas/CLAIMS.md#intel-special-operands-2026-12-27)) |
| Intel logarithm table | Using the unscaled quotient in the series fixed eight [review rows](../x87-atlas/CLAIMS.md#review-of-the-intel-models-on-intel-6-207-2026-12-27). On 32,000 fresh midpoint inputs to FYL2X and FYL2XP1, differences fell from 2,296 to 0 across all four roundings ([measurements](../x87-atlas/CLAIMS.md#intel-logarithm-table-correction-2026-12-27)) |
| Intel near-one logarithm coefficients | The ninth review row now agrees. On 80,304 fresh midpoint inputs across four roundings, differences fell from 162 to 0 ([measurements](../x87-atlas/CLAIMS.md#intel-logarithm-coefficients-near-one-2026-12-27)) |
| Intel inner logarithm sums | Two higher table terms and the last near-one term changed. Each of the nine coefficients has a measured example on both sides. On 11,164 fresh inputs chosen near the inner sums, 1,624 differed before and 0 after across four rounding modes ([measurements](../x87-atlas/CLAIMS.md#inner-logarithm-sums-on-intel-6-60-2026-12-27)) |
| Intel F2XM1 odd table terms | Refining the fifth and seventh powers reduced differences from 12,216 to 0 on 51,387 fresh inputs chosen near the inner sums. On 4,194,304 mixed inputs 0 differed before or after ([measurements](../x87-atlas/CLAIMS.md#intel-f2xm1-odd-table-terms-2026-12-27)) |
| both | precision control is ignored, as on the hardware; rounding control is honoured |

On 2026-12-27 the Intel model matched all 222 recorded DNA Calc results on Intel in
[the processor batch](../../tools/intel-batch/README.md), including two LOGEST ranges.
The previous model missed one EXP. The AMD model still matched all 222 Excel results on
AMD. These comparisons used CalcFunc’s `invoke` on x86-64
([inputs and results](../x87-atlas/CLAIMS.md#processor-batch-on-2026-12-27)).

An emulated ARM processor and x86-64 gave the same bits on 52,409 questions the fuzzer chose, under each choice below, and on the 222 where
Intel and AMD differ (2026-12-24). A real one gives them too (2026-12-28): [MAC_PLAN.md](../plan/MAC_PLAN.md), section 4.

## A choice at run time

Govert, 2026-12-06: the software version can run as Intel or as AMD, "for the calcfunc as library
and incorporated into DNA Calc upwards as a hosted option"; the default on x86-64 stays the
processor. So one build answers in all three ways, chosen by the caller (dc-vnkxi).

| `calc_func::Processor` | The four | `NumericMode` |
|---|---|---|
| `Default` | the processor on x86, the Intel model on a Mac with an Apple processor, the AMD model elsewhere | `Fast`; on that Mac `Model(Intel)` |
| `This` | the processor; `ProcessorUnavailable` where the build does not use it | `Fast` |
| `Amd`, `Intel` | that maker's software model on every machine, also on a machine of that maker, so the answers are the same on every platform | `Model(ProcessorModel)` |

The default on a Mac is Govert's choice of 2026-12-27: emulate Excel for Windows on Intel, with AMD as the option. Excel for Mac
rounds once and uses Apple's functions, so it follows neither; a setting for it is left open ([tools/mac-batch](../../tools/mac-batch/README.md)).
`NumericMode::Fast` itself stays the AMD model there, so CalcFunc's tests compare with the recorded answers of Excel on AMD.

`Processor::numeric_mode` gives the mode and `Processor::in_use` names whose answers a mode gives.
The mode is a value the caller supplies, for the life of an engine or application: `HostOptions::numeric`
for a workbook (`HostOptions::regional` hands it to the application's other workbooks),
`Session::set_processor` for a formula session, `EvalServices` for one call. It already travelled
to every calculation and thread. A file does not hold it. The values read from a file stand until
they are recalculated.

`invoke` and `invoke_slice` put the choice in a per-thread value for the length of one call and
then put back what stood before, so a call within the call of another workbook is right too. Only
the four read it. The exactly specified operations have the same bits everywhere, so they stay
where the build runs them. `excel_atan` and `excel_atan_reduced` go straight to the hardware only
when no model is asked for. A code path that reaches one of the four outside `invoke` would answer
as the default: on 2026-12-24 a temporary check for that ran under the tests of calc-func, calc-fml,
calc-engine, calc-formula-host and calc-host and met none.

A trial of the branch over 21 functions showed no slowdown of the default that stands out from the
noise between runs. As AMD a call takes 1.7 to 3.2 times as long, as Intel 3.8 to 10 times (LN, SIN, PMT, BINOM.DIST, TANH).

## Worksheet paths

The table lists where catalogue kernels reach these helpers. A listed family can have
input-dependent paths through more than one column, as well as early publication or domain
checks. Legacy aliases that dispatch to the same kernel inherit that kernel's paths.
Paths in this table are relative to `crates/calc-func/src/`.

| Worksheet functions or entry paths | x87 backend sites | Portable and binary64 sites | Source |
|---|---|---|---|
| EXP, LN, LOG10, LOG, POWER and the power operator | EXP uses F2XM1 and FSCALE. LN and LOG10 use FYL2X with different multipliers. LOG uses LN and a staged division. Nonintegral POWER reaches the LN/product/EXP chain and negative powers can use a staged reciprocal. Its integer lane multiplies with x87 staging. | Domain/zero/identity exits and the positive half-power's binary64 square root. The operator has its own small-exponent paths. | `ported/{exp_fn,ln_fn,log10_fn,log_fn,power_fn}.rs`, `catalogue/arithmetic.rs`, `ported/excel_numeric/{mod,x87_chains}.rs` |
| SIN, COS, TAN, COT, CSC, SEC | FPREM1 reduction with the x87 π constant, then FPTAN on the reduced argument (`sincos_with`): SIN and COS form their sine and cosine legs from it with FSQRT; TAN takes a reciprocal in extended precision in odd quadrants. COT, CSC and SEC stage reciprocals. | COS publishes 1 for small arguments before reduction. | `ported/{sin,cos,tan,cot,csc,sec}.rs`, `ported/excel_numeric/mod.rs` |
| ATAN, ATAN2, ACOT, ASIN, ACOS, ACOSH, ASINH, ATANH, ACOTH, FISHER, FISHERINV | Circular inverses use FPATAN directly or through the reduced-angle route. ASIN stages the square root and ACOS subtracts ASIN from π/2. Hyperbolic inverses and FISHER can reach FYL2X. FISHERINV reaches the EXP chain. | Axis, small-magnitude, special-case and publication paths include ordinary binary64 operations. ACOSH uses a binary64 square root before LN. | `ported/{atan,atan2,acot,asin,acos,acosh,asinh,atanh,acoth,fisher_fn,fisherinv_fn}.rs` |
| SINH, COSH, TANH, CSCH, SECH, COTH | SINH uses staged subtraction of two x87 EXPs in its wide lane and an EXP/LN-based `excel_expm1_internal` pair in its central lane. COSH uses staged addition of EXPs. TANH composes SINH and its own denominator, using staged arithmetic. The reciprocal functions reuse these kernels. | The small-argument correction can return the input directly. The remaining ordinary operations include the subtraction and division in the central SINH graph. | `ported/{sinh,cosh,tanh,csch,sech,coth}.rs`, `ported/excel_numeric/mod.rs` |
| IMARGUMENT, IMSQRT, IMSIN, IMCOS, IMTAN, IMCOT, IMSEC, IMCSC, IMSINH, IMCOSH, IMSECH, IMCSCH, IMEXP, IMLN, IMLOG10, IMLOG2, IMPOWER | Argument, square-root and circular/hyperbolic graphs reuse real x87 kernels. Several other cases depend on the axis: numeric IMEXP in the measured range, real-axis IMLOG10 and IMLOG2, and on-axis IMPOWER have x87 sites. | IMLN uses the CRT log and angle throughout. The CRT exp/log/trig/pow helpers serve other complex branches. For example IMPOWER has a CRT angle step on both routes and uses CRT pow and trig off-axis. Component arithmetic and text publication have their own rounding points. | `catalogue/engineering.rs`, `ported/complex_family.rs` |
| BESSELJ, BESSELY, BESSELI, BESSELK | The order/range branches in the Bessel kernels can reach staged recurrences and real trig, log and exp primitives. | Range-specific polynomial, rational and recurrence evaluation also uses binary64. | `ported/{bessel,bessel_rational}.rs` |
| NORM and LOGNORM distribution/inverse families, PHI, ERF/ERFC, CONFIDENCE variants | Staged polynomial arithmetic, x87 EXP tails, LN and staged roots for inverse tails, depending on the entry and argument. | Ordinary binary64 steps and CRT helper calls also occur in these implementations. | `ported/{normal_dist_common,normal_log_family,phi_fn,special_dist_family,confidence_test_family}.rs` |
| GAMMA, GAMMALN, GAMMALN.PRECISE, BETA/GAMMA/CHISQ/F/T distribution and inverse families | GAMMA/GAMMALN reach extended polynomial/seed stages on selected ranges. Distribution families reach combinations of x87 exp/log/pow, staged arithmetic and square roots, and extended beta/gamma series and continued fractions. Test statistics can reach these through the tail kernels. | Binary64 and CRT exp/log/pow are present in individual branches. The large-shape beta correction also has Arm-based log1p sites. | `ported/{beta_gamma_stats_family,chi_f_t_family,special_dist_family,special_math_common}.rs`, `ported/excel_numeric/{gammaln,x87_chains}.rs`, `catalogue/distributions.rs` |
| BINOM, NEGBINOM, POISSON, HYPGEOM, EXPON and WEIBULL distribution families | Binomial and Poisson mass paths include extended deviance/Stirling and x87 exp/log, with compensated exponent graphs on selected paths. Hypergeometric mass includes staged products/divisions. EXPON and WEIBULL reach the x87 exponential family. | A binomial cumulative shortcut combines Arm-based `excel_log1p` with x87-based `excel_expm1_internal`. | `ported/{discrete_dist,special_dist_family}.rs` |
| PV, FV, PMT, NPER, RATE, NPV, IPMT, PPMT, CUMIPMT, CUMPRINC, ISPMT, IRR, XNPV, XIRR, MIRR, PDURATION, RRI, NOMINAL, EFFECT | Time-value and rate kernels use staged products, differences, reciprocals and sums. Various branches also reach x87 power, log, or exp, including PMT's staged expm1 correction. | CRT power and portable exp/expm1/log1p serve selected paths, including period/principal calculations. These functions can mix backends within a single result. | `ported/{financial_time_value_family,cashflow_rate_family,cumulative_finance_family}.rs` |
| Bond and depreciation kernels | Selected PRICE, YIELD, DURATION, odd-coupon, accrued-interest, discount/yield and treasury-bill branches reach staged arithmetic, power or roots. SLN, SYD, DB and DDB have staged arithmetic and the declining-balance kernels can reach power. | Date/day-count, coupon schedule, rounding and pricing branches include ordinary binary64 and non-floating work. | `catalogue/{bonds,financial}.rs`, `ported/{bond_core_family,odd_bond_family,discount_bill_yearfrac_family,depreciation_family}.rs` |
| Basic operators, aggregates, criteria, comparisons and rounding | `Site` stages +, −, ×, ÷. Its callers include SUM, PRODUCT, SUMSQ, AVERAGE/A, SUMPRODUCT, conditional sums/means, database sums/means/products, SUBTOTAL branches, PERCENTOF, comparison tolerance, parity and multiple-based rounding. | Count, error, reference, exact-decimal and empty paths can avoid those arithmetic sites. Text-to-number coercion can separately reach the 15-digit x87 scaling graph. | `kernel.rs`, `catalogue/{arithmetic,aggregate,conditional,database,subtotal,group_pivot,comparison,information,rounding}.rs`, `value_text.rs` |
| Other arithmetic and statistical consumers | Examples include SQRT (staged FSQRT), RADIANS, COMBIN, PERMUT, PERMUTATIONA, MULTINOMIAL, CONVERT, MINVERSE, variance and paired/moment statistics, regression and ETS, and GEOMEAN's root. | Ordinary binary64, exact-integer or decimal work remains in adjacent cases. The staged root differs from a binary64 square root at some midpoints. | `catalogue/{math,statistics,statistics/ets}.rs`, `ported/{sqrt_fn,radians,combin,permut_fn,permutationa_fn,multinomial,misc_conversion_family,matrix_family,variance_common,paired_stats_common,moment_stats_family,regression_forecast_family}.rs` |

The rest of the catalogue uses its own binary64, exact arithmetic, text, reference or host
operations when no path above is reached. The operation classification is separate from the
argument reader: a numeric text argument can enter `value_text.rs` through `Site::read_text`
even for a worksheet kernel whose arithmetic never reaches x87. See the dispatch fragments
in `crates/calc-func/src/catalogue.rs` and the individual kernels under
`crates/calc-func/src/catalogue/`.

Three kinds of software numeric work matter here:

1. **Software x87.** `soft87.rs` models the extended format, precision and rounding fields,
   loads and stores, ROM constants and FPREM1. It evaluates transcendentals internally at
   higher precision and rounds once to the instruction's precision field. For example,
   `RN53(RN64(a × b))` still has two rounding points on wasm. Hardware transcendental
   microcode can deliver a different extended significand, and a difference at a binary64
   midpoint can reach the cell. Source: `crates/calc-func/src/ported/excel_numeric/soft87.rs`
   and `x87.rs` beside it.
2. **Portable infill.** `exp_portable` and `log_portable` use the Arm optimized-routines
   tables in Rust without FMA. `excel_expm1` and `excel_log1p` build on that substrate.
   These identifiers differ from `excel_expm1_internal` and `excel_expm1_spilled`, which
   compose the x87 exp/log graph. The current direct infill callers are in
   `crates/calc-func/src/ported/{financial_time_value_family,discrete_dist,special_math_common}.rs`.
3. **CRT and binary64.** `crt_libm.rs` and `crt_pow.rs` implement separate portable runtime
   graphs. An ordinary binary64 operation or `sqrt` likewise does not select the x87 backend
   (for example binary64 `sqrt` in POWER's half-power path). Native x86-64 can use SSE2 at such
   sites, and wasm uses its binary64 arithmetic. Worksheet SQRT calls `excel_sqrt_staged`.
   Source: `crates/calc-func/src/ported/excel_numeric/` and `ported/sqrt_fn.rs`.

## What the witnesses establish

Selected **full** bank rows, expressed as matched/rows, from
`crates/calc-func/witness-status.tsv`. The status file retains the measurement revision
and Excel builds per row. A family total combines argument paths and cannot identify which
instruction caused a miss.

| Path illustrated | Recorded matches |
|---|---|
| Native x87 chains | EXP 2,456/2,456, LN 1,685/1,685, LOG10 2,823/2,823, POWER 62,635/62,635, SIN 2,129/2,129, COS 3,684/3,684, TAN 2,114/2,114 |
| Hyperbolic compositions | COSH 33,550/33,550, SINH 33,547/33,550, TANH 39,025/39,028. The six misses are last-bit cases. |
| Mixed distribution graphs | BETA.DIST 1,931/2,822, GAMMA.DIST 77,946/77,975, CHISQ.DIST 4,230/4,276, F.DIST 3,263/3,314, T.DIST 4,239/4,281 |
| Real-axis complex samples | IMTAN and IMCOT each 1,209/1,209. Off-axis evidence is recorded separately in `docs/research/imtan-imcot-off-axis-2026-11-16.md`. |

A native Linux x86-64 run of `software_chains_against_the_hardware`
(`SOFT87_N=100000`, `crates/calc-func/src/ported/excel_numeric/mod.rs`) found one
different published bit pattern each for ATAN and SIN, and zero in the sampled
reduced ATAN, COS, TAN and staged SQRT paths. The arithmetic test compared five
operations over 400,000 operand pairs with zero hardware/software disagreements.
These are backend comparisons on one host. The sampled ATAN path is a primitive
chain and differs from the reduced path used by the worksheet ATAN wrapper.

The code and aggregate status cannot assign the mixed-graph misses to the portable
infill. In particular, the premise that SINH and TANH always use it is stale. To identify a
site, compare a frozen witness on both primitive graphs, with an Excel reading whose operands
separate the two results. Keep that evidence by branch and by Excel build.

The original Linux comparison included 13 LN inputs, one EXP and one COS with different
AMD and Intel results. Excel 20527 on the AMD host agreed with all 15 AMD results
(`docs/plan/WORK_SETS.md`, item 4). The EXP difference disappeared with the reciprocal
change in 5f7ce1957. The [current fixture](../../crates/calc-func/tests/f1_support/x87_cpu.rs)
retains 13 LN inputs and the COS input. The Intel model now gives the recorded Intel
result on all 14, including `bf86a175abef3a93` for COS input `4062a6de023b2c9c`.
This COS calculation uses FPTAN. A same-build Intel and AMD Excel capture would
still be valuable (dc-ymjf.7).

### Excel pins for the circular x87 chains

These tests replay exact Excel answers from Windows x64 on an AMD Ryzen 7 4800H
(`AuthenticAMD`). The source applies to each row in the named fixture.

| Test | Excel build | Rows |
|---|---|---|
| `f1_math::dc_j9k_87_cb16_unified_fptan_circular_substrate` | 16.0.20527.20196 | SIN, COS and their real, complex and Bessel callers |
| `f1_engineering::dc_j9k_85_cb15_bessel_high_asymptotic_and_backward_recurrence` | 16.0.20527.20196 | BESSELJ/BESSELY, including high seeds that use the circular chains |
| `trig_matches_live_excel_pinned_witnesses` | 16.0.20131 | W109 SIN/COS/TAN and the reciprocal functions, including COS threshold controls |
| `cot_matches_live_excel_recip_tan_pins` | 16.0.20326 | COT through TAN |
| `csc_matches_live_excel_recip_sin_pins` | 16.0.20326 | CSC through SIN |
| `sec_matches_live_excel_recip_cos_pins` | 16.0.20326 | SEC through COS |
| `t_inv_2t_df1_matches_live_excel_tan_pins` | 16.0.20326, CV2 | T.INV.2T with one degree of freedom through TAN |

Replay these rows on software x87 on any host, and on native x87 when CPUID leaf 0
reports the capture vendor. Vendor matching is the current test rule. Microcode can
also differ between processor models within a vendor. The W109 unit test directly
exercises the software chain in every build. The integration tests run through
`calc_func::invoke` with the backend selected for that build. Run
`cargo test -p calc-func --features soft-x87` to compare all seven fixtures on x86-64
with the software backend. On wasm32 that backend is active by default.

`exp_and_ln_against_live_excel` and `every_pinned_witness_row_calculates_as_pinned`
already use the 15-row vendor fixture where measured hardware results differ.
They retain the AMD Excel pins and the separate measured Intel hardware and
software expectations for those inputs. Thirteen of the known LN rows differ
from AMD Excel on the software backend. The same-build Intel Excel comparisons
and CPU provenance for older captures are tracked in dc-ymjf.7.

## Policy choices

`NumericMode` is caller-owned. `Fast` runs the build's default backend and `Model` a vendor
model for the four. An `Exact(target)` request reaches a typed unavailable result at the
numerical `Site`. The build features change the default and are useful for measurement. Sources: `crates/calc-value/src/numeric.rs`,
`crates/calc-func/src/kernel.rs` and `crates/calc-func/src/ported/excel_numeric/mod.rs`.

| Policy | What it gives | Requirement before a parity claim |
|---|---|---|
| Excel on the local CPU | Use native x87 for the measured Excel graphs on x86-64 and keep fixed CRT kernels where the evidence calls for them. A workbook can recalculate to different last bits on another CPU. | Key observations by Excel build/channel, architecture, CPU model and relevant numeric environment. Check vendor-differentiating inputs in Excel on the target, alongside ordinary public-function witnesses. |
| One portable answer | Use `Soft`'s once-rounded extended instructions on all supported targets, with the same complete worksheet graphs and fixed binary64/CRT sites. | Pin the rule and compare full-result bits on native and wasm with the same bank and edge cases. Report the disagreements with each independently captured Excel target. |
| One named CPU's Excel answer everywhere | Reproduce a chosen and versioned target in software, for example the AMD Ryzen 7 4800H environment. | Obtain an instruction model and same-build Excel evidence broad enough to substantiate it. The available rows can test a model. They cannot define its answers on unseen inputs. |

For portability, start evaluation of the once-rounded software policy with the existing
`soft-x87` feature. For CPU parity, retain the local hardware path as an explicitly
identified target while dc-ymjf.7 gathers the Intel and AMD readings. A host can choose a default and supply its capabilities. Preserve the chosen policy
through nested calls, asynchronous work and recalculation. Apply a changed policy to the
whole calculation, so results and cached dependents have one provenance. If the selected
Excel environment is unavailable, return the typed unavailable result.

Expose the requested policy, the backend and its provenance with calculation results and
witness reports. The handbook can then give matched/total counts for a named Excel target
and for the portable policy separately, alongside the first known differing input and the
observed bits. The choice of product default and any workbook persistence format belong to
an owner decision following those measurements.
