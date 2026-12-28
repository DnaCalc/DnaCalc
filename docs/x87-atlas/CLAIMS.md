# The x87 atlas: claims

Ids, statuses and evidence as [PLAN.md](PLAN.md), section 2, defines them. Class `INTEL-6-60` is
host dna-koderbot (CPUID `000306c1`, "Intel Core Processor (Haswell, no TSX)", KVM, microcode 0x1
as Linux reports it). Evidence files are in `hosts/dna-koderbot/`: `settle.txt` (`x87-atlas
settle`) and `canary.tsv` (`x87-atlas canary`, set version `x87-canary/2`: the 454 lines of
version 1 with the digests first committed at 2d25082da, three model columns added with
dc-gj1cr.9, and 408 lines for the memory forms, loads, FCOMI, FUCOMI and FISTTP m32 and m16). "Random operands" are the 20,000 of the settle probe per
instruction, in the documented range.

Every claim here is single-class until the AMD hosts and the second Intel host run the same two
commands (dc-gj1cr.3).

## Control word

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.CTRL.DOC-INTEL.PC-scope` | Precision control affects only the add, subtract, multiply, divide and square-root families | documented | SDM v1 §8.1.5.2; the same in APM v1 §6.2.3.2 (`X87.CTRL.DOC-AMD.PC-scope`) |
| `X87.CTRL.INTEL-6-60.PC-ignored` | F2XM1, FYL2X, FPATAN, FPTAN, FYL2XP1, FSIN, FCOS, FSINCOS, FSCALE and FRNDINT return the same bits under 123f and 103f as under 133f: 0 of 20,000 random operands differ, for each | measured | settle.txt, first table, columns `pc53_differs`, `pc24_differs` |
| `X87.CTRL.INTEL-6-60.PC-honoured` | FADD, FDIV and FSQRT round to 53 and 24 bits under 123f and 103f (the low 11 and 40 significand bits are zero on 20,000 of 20,000) and equal the software x87 on every row | measured | same table |
| `X87.CTRL.INTEL-6-60.RC-honoured` | All eight transcendentals honour rounding control: RD <= RN <= RU on 20,000 of 20,000 each; RZ equals RD for a positive result and RU for a negative one on every row; the RD and RU results are one unit apart (F2XM1: equal on 36 rows, FPATAN on 199, FSIN 6, FSINCOS 3, FCOS 6) | measured | same table. FCOS's 4,217 rows under `_2plus` are 1 - 2^-64 against 1.0, one unit across a binade: the first runner's order key kept the integer bit (fixed in dc-gj1cr.11; the AMD-23-1 file made after the fix counts them under `_1`) |
| `X87.FPTAN.INTEL-6-60.RC-tiny` | For an operand below 2^-32 in magnitude, FPTAN under RN returns the operand (845 of 845 rows with exponent -40..-33), and in the direction toward zero it returns one unit less than the operand on 733 of those 845, although tan x > x. None of the 3,251 rows with exponent -32..-1 does that | measured | canary rows `FPTAN.random.{133f,173f,1b3f}`; Intel's bound for the directed modes is 1.5 ulp (SDM v1 §8.3.10) |
| `X87.CONST.INTEL-6-60.RC` | FLDPI, FLDL2E, FLDLG2 and FLDLN2 are one unit lower under RD and RZ than under RN and RU; FLDL2T is one unit higher under RU than under the other three; precision control changes none; FLD1 and FLDZ never change | measured | settle.txt, constants table (42 values); matches "an internal 66-bit constant is rounded" (SDM v2, APM v5) |

## Status word

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.FLAG.INTEL-6-60.C1-exact-ops` | For FADD, FMUL, FDIV and FSQRT, C1 is set exactly when the result is one unit above the truncated exact value: 20,000 of 20,000 each | measured | settle.txt, second table |
| `X87.FLAG.INTEL-6-60.C1-internal` | For the transcendentals C1 reports the last rounding of the instruction's internal value: it is set on rows whose result equals the truncated exact value (F2XM1 1,979, FYL2X 1,260, FPATAN 487, FPTAN 4,057, FYL2XP1 1,889 of 20,000) and clear on rows one unit above it (13, 0, 22, 327, 143) | measured | same table; the exact value is the software x87's. Where RD, RN and RU are measured, C1 under RN only repeats which of RD and RU RN chose: a consistency check, not a further constraint. Row by row against the hardware's own RZ (settle after dc-gj1cr.11): C1 = (RN != RZ) on 20,000 of 20,000 rows of each instruction on AMD-23-1; INTEL-6-60 rerun under dc-gj1cr.3 |
| `X87.FLAG.INTEL-6-60.PE-always` | PE is set on 20,000 of 20,000 random operands of F2XM1, FYL2X, FPATAN, FPTAN, FYL2XP1 | measured | same table |
| `X87.FLAG.INTEL-6-60.DE-transcendentals` | A denormal operand raises DE in F2XM1, FYL2X, FPATAN, FPTAN, FYL2XP1, FSIN, FCOS, FSINCOS (and FADD, FMUL, FSQRT, FRNDINT, FXTRACT, FSCALE, FPREM1); a denormal result of F2XM1, FPTAN, FYL2XP1, FSIN, FSINCOS also raises UE and PE | measured | settle.txt, DE table; documented on both vendors' instruction pages |
| `X87.FLAG.INTEL-6-60.undefined-codes` | `FNCLEX` leaves C0 to C3 as the previous instruction set them; an instruction that does not define them returns them unchanged | measured | the first settle run showed FXAM's codes in the following rows; the runner now starts each execution with FNINIT |

## Special operands

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.SPECIAL.INTEL-6-60.ENC-unsupported` | An unnormal, pseudo-zero, pseudo-infinity or pseudo-NaN operand raises IE and gives the real indefinite on 104 of 104 rows over 18 instructions (the binary64 default NaN from FSTP m64, the integer indefinite from FISTP m32); FXAM raises nothing and classifies all four as unsupported | measured | settle.txt, special encodings; SDM v1 §8.2.2, APM v1 §6.3.4.2 |
| `X87.SPECIAL.INTEL-6-60.ENC-pseudo-denormal` | A pseudo-denormal is taken as a denormal with exponent 1 and raises DE | measured | same; both manuals |
| `X87.NAN.INTEL-6-60.SELECT` | Of two quiet NaNs the larger significand is returned whichever operand holds it; with equal significands and different signs the positive one; a signalling with a quiet NaN gives the quiet one and IE; two signalling NaNs give the larger, quieted, and IE. The same on FADD, FMUL, FDIV, FPREM1, FSCALE, FYL2X, FPATAN, FYL2XP1 (80 rows) | measured | settle.txt, NaN table; SDM v1 table 4-8. AMD calls the equal-significand, different-sign case undefined (APM v1 table 6-7, note 4): `X87.NAN.DOC-AMD.SELECT-sign` is open until an AMD host runs it |
| `X87.SPECIAL.INTEL-6-60.NaN-operand` | A quiet NaN operand comes back with its payload from every transcendental, without IE | measured | settle.txt. The software x87 returns the indefinite instead (PLAN.md M11) |

## Outside the documented ranges

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.F2XM1.INTEL-6-60.RANGE-outside` | For a magnitude above 1 (10 operands from 1 + 2^-63 to 2^63) F2XM1 returns the operand with PE set; F2XM1(1) = 1 and F2XM1(-1) = -0.5 | measured | settle.txt, ranges table; "undefined" in both manuals |
| `X87.FYL2XP1.INTEL-6-60.RANGE-outside` | Beyond the bound FYL2XP1 still returns log2(1 + x) at 0.3, 0.5, 1, 3, -0.3, -0.5 (to the digits printed); at -1 and -2 it returns the operand | measured | same; the vendors document different bounds (INVENTORY.md) |
| `X87.FPTAN.INTEL-6-60.RANGE-2p63` | At 2^63 FPTAN, FSIN, FCOS and FSINCOS set C2 and leave the operand in ST(0); just below 2^63 they compute. FPTAN and FSINCOS push nothing (SDM v2) | measured; the push measured on AMD-23-1 only | same. The INTEL-6-60 file was made by the first runner, which stored a second, empty register and printed the real indefinite as a first result: the runner's stack underflow, not a result (dc-gj1cr.11). With the corrected runner (TOP read from the status word) `hosts/dna-firehorse/settle.txt` shows one value, the operand; INTEL-6-60 is rerun under dc-gj1cr.3 |
| `X87.FSIN.INTEL-6-60.VALUE-pi66` | FSIN(FLDPI) is exactly -2^-64 and FPTAN(FLDPI / 2) exactly -2^65 | measured | same; the 66-bit pi of SDM v1 §8.3.8 |
| `X87.FPREM.INTEL-6-60.EDGE-partial` | With an exponent difference of 69, FPREM and FPREM1 set C2 and return the same partial remainder (exponent 32 against a modulus of exponent 1) | measured, the number of quotient bits per step is open | same; Intel leaves the count implementation-dependent between 32 and 63, AMD documents 32 + (difference mod 32) |

## Repeatability

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.ALL.INTEL-6-60.VALUE-repeat` | An execution repeats: 0 of 66,000 immediate repetitions (2,000 per instruction) gave another result or status word, and two canary runs gave byte-identical files (862 digest lines, 1,942,114 rows) | measured | settle.txt, last line; canary.tsv |

## The interval probe (dc-r5jsp)

`deep.tsv` (`x87-atlas deep`, walk sets `x87-deep/2`, HARNESS.md section 5): 256 walks of 4,096
significands for each of the four (consecutive for F2XM1 and FYL2X, 2^20 units apart for FPATAN
and FPTAN), every row under RN, RD and RU, 4,194,304 rows, 21 s. A second run gave a
byte-identical file. Errors are `|v| - |E|` in ulps, `v` the internal
value the three results bound, `E` the exact value (good to 2^-58 ulp).

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.ALL.INTEL-6-60.RC-one-internal-value` | F2XM1, FYL2X, FPATAN, FPTAN: on every one of the 4,194,304 walk rows the RD, RN and RU results are one internal value rounded three ways (RD <= RN <= RU, at most one unit apart, RN at one end), and C1 under RN reports the side RN took | measured | deep.tsv, columns `consistent` and `c1_odd` (4,096 and 0 on every line). The walks stay above 2^-18; FPTAN's directed results below 2^-32 (`X87.FPTAN.INTEL-6-60.RC-tiny`) are not of this form |
| `X87.F2XM1.INTEL-6-60.VALUE-walks` | No walk is explained by one smooth error: 0 of 256. The narrowest error window per walk is 0.0001 to 0.421 ulp (median 0.117); the fewest rows to drop for one error, 1 to 927 (median 256). 945,947 of 1,048,576 rows equal the exact rounding | measured | deep.tsv, F2XM1 lines: an internal rounding step shows in every walk |
| `X87.FYL2X.INTEL-6-60.VALUE-walks` | With y = 1: no walk locates one smooth error. One of 256 intersects (walk 58, x near log2(e)/4, where the result moves exactly one unit per step, so its intersection is 0.49 ulp wide and says nothing); the other windows are 0.121 to 0.357 ulp (median 0.230), against 1/8 for a cut at 67 bits alone. The Intel model equals 999,432 of 1,048,576 rows, the exact rounding 934,877 | measured | deep.tsv, FYL2X lines |
| `X87.FYL2X.INTEL-6-60.VALUE-cut67-step` | The 96 walk rows the cut-67 model misses are each one 2^-67 step (1/8 ulp at y = 1) from it: the hardware returns the rounding of the model's internal value one step lower in magnitude on 77 rows (centres 0.75 and just above 1) and one step higher on 19 (0.75 once, 1.4, 10). On 50 of the 100 rows (96 walk, 4 random) the model's internal value is the RN midpoint and the hardware's is on one side of it. So the hardware cuts to 67 bits a logarithm that is itself a little off, by less than a step | measured | `fyl2x-intel-misses.tsv` (`x87-atlas intervals` on the rows `canary --listed` gives for the model; column `fyl2x_cut67_error` against `err_lo`, `err_hi`) |
| `X87.FPATAN.INTEL-6-60.VALUE-walks` | As ATAN calls it (`FPATAN(x, 1)`, 2^-16 <= abs(x) < 1, walks 2^-31 of x wide): 186 of 256 walks are explained by one smooth error, located to 0.00014 ulp (median intersection width; 155 walks to 1/4096 or better, the widest 0.0031), the errors between -0.044 and +0.050 ulp; 70 are not (windows 0.0001 to 0.059 ulp, median 0.0054; 1 to 192 rows to drop). 1,038,919 of 1,048,576 rows equal the exact rounding | measured | deep.tsv, FPATAN lines |
| `X87.FPTAN.INTEL-6-60.VALUE-walks` | 2^-17 <= abs(x) < pi/4, walks 2^-31 of x wide: no walk is explained by one smooth error (windows 0.012 to 0.346 ulp, median 0.157; 37 to 549 rows to drop). 1,004,773 of 1,048,576 rows equal the exact rounding | measured | deep.tsv, FPTAN lines |
| `X87.FPATAN.INTEL-6-60.RC-chain-atan` | As ATAN calls it, under RD and RU the hardware equals the exact rounding on 3,405 and 3,407 of 4,096 rows of `chain-atan` (abs(x) from 2^-60), against 4,091 under RN | measured | canary.tsv (`x87-canary/3`), `FPATAN chain-atan 173f, 1b3f` |

## The software x87 against the hardware

The following rows compare the reference implementation with the
hardware's first result under 133f, from canary.tsv. The vendor models
have separate measurements below. CalcFunc uses four Intel models in
its calculation chains. The atlas also exercises Intel FSIN, FCOS,
FSINCOS and FYL2XP1.

| Id | Set | Equal of rows |
|---|---|---|
| `X87.SOFT.INTEL-6-60.VALUE-exact-ops` | FADD, FSUB, FSUBR, FMUL, FDIV, FDIVR, FSQRT, FRNDINT, FSCALE, FABS, FCHS `random` | 4,096 of 4,096 each |
| `X87.SOFT.INTEL-6-60.VALUE-memory-forms` | The 24 memory and integer forms of the arithmetic, `random`; FILD m16, m32, m64 and FBLD, `random` | 4,096 of 4,096 each |
| `X87.SOFT.INTEL-6-60.VALUE-loads` | FLD m32, FLD m64 over every bit pattern (a NaN operand is not modelled by the runner) | 4,076 of 4,076; 4,091 of 4,091 |
| `X87.SOFT.INTEL-6-60.VALUE-f2xm1` | `random`; `walk` (exact rounding; the Intel model is below) | 3,674 of 4,096; 3,752 of 4,096 |
| `X87.SOFT.INTEL-6-60.VALUE-fyl2x` | `random`; `walk`; `chain-ln`; `chain-log10` | 3,850; 3,762; 3,848; 3,846 of 4,096 |
| `X87.SOFT.INTEL-6-60.VALUE-fpatan` | `random`; `walk`; `chain-atan`; `chain-atan-reduced` | 3,993; 4,015; 4,091; 3,819 of 4,096 |
| `X87.SOFT.INTEL-6-60.VALUE-fptan` | `random`; `walk` | 3,883; 3,943 of 4,096 |
| `X87.SOFT.INTEL-6-60.VALUE-fyl2xp1` | `random`; `walk` (3,072 rows inside the software's range) | 3,654 of 4,096; 2,795 of 3,072 |
| `X87.SOFT.INTEL-6-60.VALUE-special` | `special` sets: FADD, FMUL, FDIV, FSCALE, FYL2X, FPATAN of 2,209; FSQRT, FRNDINT of 47 | 1,341; 1,265; 1,277; 1,265; 1,352; 1,260; 36; 37 |
| `X87.SOFT.INTEL-6-60.PC-transcendentals` | The software x87 rounds the transcendentals to the precision-control width; the hardware does not: under 123f it equals the hardware on 8 (F2XM1), 9 (FYL2X), 18 (FPATAN), 8 (FPTAN), 4 (FYL2XP1) of 20,000 | contradicted model, fixed for the vendor backends in dc-gj1cr.9 |

## The Intel model of FYL2X

Since 2026-12-25 (dc-gj1cr.5) the model follows the steps the processor takes, found from our own
runs of the instruction on INTEL-6-207: the free choice of y makes the whole 67-bit logarithm
before the multiplication visible. The steps and constants are in calc-func
`soft87::fyl2x_intel_log2`. They replace every form described further down, which stays as the
record of how the older model was reached.

| Id | Set | Intel model equal of rows (RN; RD; RU) | Exact rounding |
|---|---|---|---|
| `X87.FYL2X.INTEL-6-207.VALUE-holdout-steps` | `map-ln`; `map-log10`; `map-pow`, `map --seed 0x7c412251 --rows 1048576`, numbers not used in the fit | 1,048,576; 1,048,576; 1,048,576 / 1,048,576; 1,048,576; 1,048,576 / 1,048,576; 1,048,576; 1,048,576 of 1,048,576 each | 982,990; 982,981; 982,981 / 983,122; 982,835; 982,835 / 983,223; 982,956; 982,956 |
| `X87.FYL2X.INTEL-6-207.VALUE-log-67` | The 67-bit logarithm itself, random x (the C form of the same steps) | 22 of 64,000,000 differ, with the near-one constants of 2026-12-25 | |
| `X87.FYL2X.INTEL-6-207.VALUE-model-test` | calc-func test `fyl2x_models_against_this_processor` | 20,000 of 20,000 to nearest and toward zero | |

A power of two below 1 has no exact logarithm on the hardware: log2(1/2) is one unit at 67 bits
short of -1, so with y = 1 rounding up gives `bffe:ffffffffffffffff`. The result for 1/2 was
recorded on INTEL-6-207 and confirmed on INTEL-6-60 on 2026-12-27.

### Review of the Intel models on INTEL-6-207 (2026-12-27)

Answers of INTEL-6-207 that the author of the 2026-12-27 changes did not have, each row under RN,
RD and RU together, both FSINCOS results included: 500,000 rows for each of the eight
instructions, 0 of 4,000,000 differ. Fresh rows from another seed (`0xf43bc28381c04a5d`,
4,000,000 for each instruction): 0 of 32,000,000 differ. On those the models before the changes
differed on 15,853 (F2XM1), 101 (FPATAN), 54 (FPTAN) and 0 (FYL2X). FYL2X again, 40,000,000 fresh
rows: 0 differ before and after. Constructed operands (table edges and centres, path limits,
powers of two, multiples of pi, integers, simple fractions, special values): 0 of 5,423,670 differ
under eight control words. AMD model before and after: the same on 20,786,752 comparisons.

`X87.FYL2X.INTEL-6-207.VALUE-known-misses`, `X87.FYL2XP1.INTEL-6-207.VALUE-known-misses`: a search
for operands that bring an inner 64-bit rounding within 1/1024 of a unit of its midpoint, among
about 44,000,000 draws for FYL2X and 40,000,000 for FYL2XP1, found the following differences at ca15448818. The first FYL2X row
is on the near-one path, and the model before 2026-12-27 had it right. The other four are on the
table path, and that model missed them too. The same search found 0 for F2XM1 (35,000,000 draws),
FPTAN, FSIN and FCOS (20,000,000 each) and FPATAN (50,000,000, of which only 36 came close enough
to a midpoint to tell).

| Instruction | y | x | Rounding | Processor | Model |
|---|---|---|---|---|---|
| FYL2X | `bfff:cfb2829489daf662` | `3fff:8e269f9b4545f236` | RD | `bffc:fb5cb736eb97166c` | `bffc:fb5cb736eb97166d` |
| FYL2X | `bfff:8e92cd616d9f1bcd` | `3ffe:c89400dd9f03818f` | RN | `3ffd:c8bb4fe0e70f4c74` | `3ffd:c8bb4fe0e70f4c75` |
| FYL2X | `bfff:8bae5e03c784890c` | `3fff:9436e8d4d0f74cdc` | RN | `bffc:ec635e9774ba3cb4` | `bffc:ec635e9774ba3cb5` |
| FYL2X | `bfff:fe10d27fe816ba6b` | `3fff:9433bf89697d03f7` | RD | `bffd:d6dc5e5a645decf4` | `bffd:d6dc5e5a645decf5` |
| FYL2X | `3fff:82d970e39f6ffdf4` | `3ffe:cc7a5ed013913ebc` | RD | `bffd:a9af3a950c27d625` | `bffd:a9af3a950c27d626` |
| FYL2XP1 | `3fff:bf0e68ee390ef6a4` | `bffc:a132c061491b9e14` | RN | `bffd:bcd9ed06655dbf1f` | `bffd:bcd9ed06655dbf1e` |
| FYL2XP1 | `3fff:a904ab099d92d43b` | `bffc:bfb324139e143f8f` | RD | `bffd:ca2c35f59e670967` | `bffd:ca2c35f59e670966` |
| FYL2XP1 | `3fff:ec6a44d92ed0e787` | `bffc:bf9327d50de9045c` | RD | `bffe:8d4aeb063539d4a4` | `bffe:8d4aeb063539d4a5` |
| FYL2XP1 | `bfff:bde688f2f8aa63eb` | `3ffd:cd5fbd8c520d9c2c` | RD | `bffe:b8cde0dad5efa4c9` | `bffe:b8cde0dad5efa4c8` |

### Second review on INTEL-6-207 (2026-12-28)

74295d52d gives this processor's answer on everything asked. Random
operands: 0 of 4,000,000 held back from the author and 0 of 32,000,000
fresh ones differ, equal shares of the eight instructions. Before these
repairs (24077806c) the fresh set showed 15,996 differences in F2XM1,
95 in FPATAN and 34 in FPTAN, and none in the others.

A separate search, written for the review, aimed at two to five
roundings at once: 0 differences on 132,974 operands where the inner
choice reaches the result (FPATAN 14,682, FPTAN 71, F2XM1 357, FSIN and
FCOS 54,497, FSINCOS 63,367), and 0 on 247,171 operands saved from
earlier reviews. The rows recorded on INTEL-6-60 give the same answers
here. For each of the 11 coefficients changed after 27ac7dcb0, a
recorded operand rejects each neighbour at 67 bits.

The review's search saw no visible crossing of both deep sums of direct
FPATAN, the innermost F2XM1 table sums, the innermost FPTAN table sine
sum or the deepest odd sums of small FSIN and FCOS. Those rest on the
operands recorded with the coefficients. No operand is known where the
Intel model differs from an Intel processor.

### Intel FPATAN quadrant controls (2026-12-28)

Software test only, on an AMD machine. On seed 28107, the
[focused search](HARNESS.md#directed-search) found both one-step
changes in magnitude for each of the six small coefficients and each
of the four table coefficients. It took 4,274,329 attempts and 185
selected pairs on `small-quadrant`, and 3,558,814 attempts and 100
selected pairs on `table-quadrant`. Each fault was planted separately
and compared with the unchanged Intel model. Replaying those pairs
with the literals changed in a separate copy also exposed the eight-step
increase in the second table coefficient. On seed 28128 all 20 changes
were visible again, after 11,191,959 and 1,326,588 attempts respectively.
No Intel processor was queried.

### Intel small sine and cosine crossings (2026-12-27)

FPTAN and FSINCOS evaluate a single chain per function. FSIN and
FCOS split the same coefficients into two chains. An initial fit to
the paired instructions lost FSIN inputs. At a midpoint in one
half of a split series, find the threshold of its inner sum and
divide back by the fourth power. That constrains the last coefficient
of that half independently. Combine both halves with the paired
bounds. The even cosine sum exceeds 1/2, so the step size for the
search doubles there.

Changes in magnitude on the 67-bit grid relative to ca15448818,
with the first two coefficients fixed, on INTEL-6-60. The ranges
are conditional on the earlier choices and the arithmetic in the
model. The last two columns give the initial choice in parentheses.

| Series | Index 2 | Index 3 | Index 4 | Index 5 |
|---|---:|---:|---:|---:|
| H | 0 | +25 | 27,836…27,850 (27,843) | 21,689,415…21,691,747 (21,690,581) |
| G | −1 | −324 | 3,326,367…3,326,448 (3,326,407) | 8,379,779,630…8,379,781,097 (8,379,780,364) |

On 176 fresh crossings (7460–7467), checking all four rounding
modes, differences fell from 9 on FPTAN, 22 on FSIN, 34 on FCOS and
9 on FSINCOS to 0 each. `intel_trig_small_inner_sums` also guards
an input lost in a preliminary fit.

On 28 December we used the ratio of the two phase speeds to
solve for both midpoints more closely. Approximate the ratio by
a fraction, then step straight to the residue class where the
second sum can round either way. Check the nearby operands after
including curvature of the fourth power. All four initial choices
above were off. The following are changes in magnitude from
27ac7dcb0. Each interval contains one grid point.

| Term | Lower bound | Upper bound | Change |
|---|---:|---:|---:|
| H[4] | +0.910 | +1.733 | +1 |
| H[5] | −559.013 | −558.231 | −559 |
| G[4] | −12.046 | −11.912 | −12 |
| G[5] | +16.441 | +17.345 | +17 |

The eight witnesses in `intel_trig_small_last_terms` reject both
neighbours in every case. On 34 fresh inputs (7930–7933 and
7940–7942), FSIN differences fell from 6 to 0 and FCOS from 7 to 0.
FPTAN and FSINCOS agreed on these probes before and after.

### Intel table cosine crossings (2026-12-27)

FPTAN, FSIN, FCOS and FSINCOS use the same cubic P in the table
correction for cosine. Atlas seed 7175 exposed differences on all
four. In units of the 67th bit relative to ca15448818, solving the
intervals on INTEL-6-60 gives −70 for P[2] and between −1,596,387
and −1,595,636 inclusive for the magnitude of P[3], holding P[0]
and P[1] fixed. The first refinement used −1,596,012. The sine cubic Q initially stayed unchanged.
Those probes left its last magnitude between −2,681 and +10 steps
with the preceding coefficients fixed.

For P the ratio of successive phase speeds is nearly 15/4. Walk
every fourth inner midpoint, solving for the drift that puts
the outer sum at a midpoint too. Then vary the centre and sign
of the displacement to expose the result. Across four rounding
modes on 345 fresh crossings (seed 7210), the numbers of inputs
that differed fell from 77, 33, 27 and 60 respectively to 0 each.
See `intel_trig_table_cosine_crossings`. The two small polynomials
use a different evaluation below 1/4 and need separate checks.

**Table cosine regression resolved on 2026-12-28.** Raising the focus budget to
200,000 at seed 7175 exposed a new difference that was correct
before the P change. At `3ffe:be8c27294b7f80c8` FPTAN under RN
gives `3ffe:ebca30079d3893d9` on INTEL-6-60 and
`3ffe:ebca30079d3893d8` in 27ac7dcb0. At the opposite displacement
from the same centre, `3ffe:a173d8d6b4807f38`, FSIN and the sine
of FSINCOS under RU give `3ffe:96f5dec935d6fa78` on the processor
and `3ffe:96f5dec935d6fa77` in 27ac7dcb0. Both signs expose it.

Aim at all three Horner midpoints together. A displacement has to
survive the spacing of the input after adding the centre. Reverse
the three roundings for each surviving observation. With P[2] fixed,
the bounds on the change in P[3] magnitude are +167.564 and +168.037
in units of its 67th bit relative to 27ac7dcb0. Only +168 survives.
`intel_table_cosine_final_term` includes the six signed results and
two witnesses rejecting the adjacent values. On 14 new crossings
(seed 7860), differences on FPTAN, FSIN, FCOS and FSINCOS fell from
7, 2, 2 and 4 to 0 each under the four modes. The 4,117 earlier
inputs replayed across these four instructions lost no answers.

### Intel table sine crossings (2026-12-28)

The Q cubic has another rounding to get through. At three simultaneous
Horner midpoints solve also for a rounding boundary of the sine of
the displacement. Predict the drift from 21/8 and include the curvature
in mapping the predicted square back to a displacement. Check the
neighbouring 64-bit outcomes before choosing a table centre.
On INTEL-6-60 the magnitude of Q[3] needs a change between −2,329.496
and −2,328.681 units of its 67th bit relative to 27ac7dcb0. Only
−2,329 fits. `intel_table_sine_final_term` includes the two limiting
probes. On 23 additional inputs (7980), differences for FPTAN, FSIN,
FCOS and FSINCOS fell from 8, 6, 2 and 8 to 0 each under the four modes.

### Intel FPATAN inner cuts (2026-12-27)

With t the reduced quotient, z = RN64(t cut64(t)), the table
path forms the fourth power by cutting z² to 67 bits. Rounding
z² to 64 bits required the change in the third coefficient to be
both at least −1,611 and at most −1,616 steps. Cutting instead
gave the single integer −1,613. For the odd half the bounds on
the second coefficient also conflicted. Rounding that half to 64
bits before multiplication by z gave +1. The last coefficient's
magnitude initially moved by −55,325,418 steps inside an interval.
The regression includes separate probes of both rounding decisions.

To expose a choice at the inner cut, solve for crossings of that
cut where the cubic correction also crosses a unit of t. Invert
the table transform, then vary the denominator to realise t with
a pair of extended operands. See [the search command](HARNESS.md)
and seed 6250. On INTEL-6-60, fresh seed 6252 with 5,000 draws and
5,000 focused attempts supplied probes for sign, quadrant and
neighbour checks. Of those 192 inputs, 16 differed before and 0
after in any of the four rounding modes.

On 28 December we walked midpoints of the table odd sum and
predicted where its product with z would cross the 67-bit grid of
the even sum. At these simultaneous crossings, the last coefficient
of the table polynomial still caused differences. Its magnitude
needed a further change between −4,353.682 and −4,352.529 grid
steps from 27ac7dcb0. Only −4,353 fits. Twelve fresh pairs (7889)
including their sign, neighbour and quadrant variants gave 12
differences on 288 inputs before and 0 after. With the new value,
cutting the odd half instead of rounding it breaks 54 of 130 pairs
targeted at this decision. See `intel_fpatan_last_table_term`.

The direct path through 3/64 also had counterexamples. Seed 6251
found y = `3ffb:92f482c490800b69`, x = `3fff:ddd193438a052164`.
Under RD the processor returned `3ffa:a980e3dd24e33dbf` and the
earlier model `3ffa:a980e3dd24e33dc0`. Another direct input,
y = `3ffa:ae862acc4c7ed10d`, x = `3fff:93a880fe24da41c6`,
moved the other way under RD. The processor gave
`3ffa:97386b64c6894b9d` and the model `3ffa:97386b64c6894b9c`.

Cutting z² to 67 bits on both paths explains both directions.
For the direct polynomial the odd sum must still be cut. Rounding
that sum breaks 111 of the earlier direct questions even with
the corrected fourth power. Five new pairs (7482) plus their
neighbours, reflections and swaps gave 14 differences on 120
inputs before, 0 after across the four rounding modes. See
`intel_fpatan_direct_fourth_power`.

### Intel direct FPATAN inner sums (2026-12-28)

The INTEL-6-207 review found three pairs where the last even term
was wrong. They reproduce on INTEL-6-60. The odd mismatch at
y = `3ffb:b9ed0d66c1167599`, x = `3fff:fadd91749aebe471` was
also confirmed, including when swapping the operands for a
nearest-rounding difference. All four pairs are now regressions
in `intel_fpatan_direct_inner_sums`.

For v = cut67(z²), solve for crossings of the outer cut of
c0 + v (c2 + v c4). Predict the phase of the inner 64-bit rounding
and the cubic product at each crossing. Check neighbouring values of
the quotient because z uses a truncated copy. On the odd side also
require z times the odd sum to cross a boundary. Inverting the
inner midpoint through the cut product gives a bound on c4 or
on c3 + v c5. The odd constraints at different v exclude changing
either term alone. The odd inner phase advances by about 87/506
of a unit per cut. That lets the solver skip to the residue class
near the midpoint.

Changes in magnitude from 27ac7dcb0 in units of the 67th bit
are −19 for c3, −8,222 for c4 and −1,277,219 for c5. With c3
fixed the crossings bracket c5 between −1,277,219.071 and
−1,277,218.721. The c4 crossings bracket it between −8,222.113
and −8,221.964. With the other terms fixed each of the six
coefficients has probes rejecting both one-step neighbours.
Nine fresh pairs (7841 and 7842) with their neighbours, reflections
and swaps gave 16 differences on 216 inputs before and 0 after
across the four rounding modes.

The last six cases in `intel_fpatan_direct_inner_sums` show why
one odd term cannot compensate for a change in the other.
Fix c4 at the even result. For each c3 choice, vary c5 through
the transition in each of two processor answers. These are
inclusive integer limits on the changes in magnitude.

| Change to c3 | Minimum change to c5 | Maximum change to c5 |
|---:|---:|---:|
| −20 | −450,388 | −1,067,323 |
| −19 | −1,277,219 | −1,277,219 |
| −18 | −1,486,193 | −2,100,489 |

Only the middle pair overlaps. The two coefficients have the
same exponent. For one step in c3 the threshold of c5 moves
by about 1/v steps in the other direction. The incompatible
bounds move further apart at more distant choices because
the two probes have different v. See also atlas seed 7800 in
[HARNESS.md](HARNESS.md).

### Intel F2XM1 small inner sums (2026-12-27)

On INTEL-6-60, atlas seed 4824 exposed 28 different inputs below 1/4
at which the answer differed. For each half of the series, follow the
drift of the two outer sums relative to a ratio of 7/4 or 21/8,
then keep the crossings that also expose the next sum. Work backwards
through the rounded products to bound the last two coefficients.
Relative to 648598b5f in units of the 67th bit, the tenth power moves
+12 and the eleventh moves −571. For the twelfth the interval was
(−74464.46, −74449.50), so the first fit used −74457. The bounds assume
the current evaluation order and the other coefficients.
The earlier 28 inputs agree after the change. On 31 further crossings
(seeds 4981 and 4982), comparing all four rounding modes, 3 differed
before and 0 after. See also `intel_f2xm1_small_inner_sums`.

On 28 December we aimed at all four even sums together. At a
midpoint of the innermost sum the square z is known. Split
the midpoint index into blocks of 32,768 and an offset. Tabulate
the two next phases by offset, then look up offsets that cancel
the phases at the start of each block. Allow for curvature and
check the outermost sum before inverting z for the operand.
Test both signs and retain cases where changing the innermost
rounding reaches the result. The cuts and midpoint parities
give lower and upper bounds of −4.708 and −3.572 relative to
27ac7dcb0. Only −4 fits, for a total of −74,461. Ten of 29
distinct inputs exposed the old value. On five fresh crossings
(seeds 8060 and 8061), two differed before and none after.

### Intel F2XM1 even table terms (2026-12-27)

The earlier minimax values for powers 4 and 6 missed inputs near two
successive midpoints. With t the reduced argument and z = cut67(t²),
form H = RN64(a + cut67(zb)) and h = RN64(1/2 + cut67(zH)). Move
the input to a midpoint of h. Keep it when the two choices of h
round t + cut67(zh) differently and the difference survives the
table addition. Invert the cuts and nearest decisions to bound a + zb.
The first 73,039 measurements on INTEL-6-60 fixed a. Near the upper
end of the reduction, eight consecutive units of H move h by almost
fifteen of its units. Solving for the drift puts both sums near their
midpoints and distinguishes neighbouring b values.

On the 67-bit grid the changes from ca15448818 are +94 and −28,047,225
units respectively. Holding a fixed, the measured interval for the
second change lies between −28,047,225.064 and −28,047,224.987 units.
The atlas now includes this selection in `search --only F2XM1`.
The original generic search missed the one-bit even coefficient
control. The two-midpoint search caught it.

Fresh questions on INTEL-6-60 used SplitMix64. A difference in any of
RN, RD, RU or RZ counts once per input. The mixed sample covers both
signs and exponents from −1 through −68.

| Selection | Seeds | Inputs | Before | After |
|---|---|---:|---:|---:|
| Near both midpoints, distinguishing close b values | 4711 | 935 | 200 | 0 |
| Near the outer midpoint | 4712, 4713 | 93,875 | 2,484 | 0 |
| Mixed | 4710 | 4,194,304 | 0 | 0 |

### Intel F2XM1 odd table terms (2026-12-27)

With z = cut67(t²), write G = a + z(b + zc) for the odd polynomial,
with cuts at 67 and sums rounded to 64 bits. Look for an outer
midpoint of G where t z G is also near a half-unit of t. Estimate
the change in that second residue between successive midpoints of
G. Keep only the crossings where the two neighbouring G values
change the result in at least one mode at some table centre.

For each such result invert both rounds and both cuts. This bounds
the unrounded b + zc. To distinguish neighbouring c values put
b + zc on its midpoint grid. The continuous outer sum is quadratic
on that grid, with a slope close to 21/8 in the two sums' own units.
For each residue modulo eight solve the quadratic after subtracting
the 21/8 slope. Invert z to locate candidate inputs, then check
the actual rounded steps and select a table centre. These questions
fix changes of −6,357 and +4,576,296,960 steps in b and c on their
67-bit grids. On 93,621 selected inputs each of the five even and
odd coefficients had a witness against a one-step change in either
direction, holding the others fixed.

Fresh INTEL-6-60 comparisons against the model with the even repair
count an input once across RN, RD, RU and RZ. The two-sum sample
includes crossings aimed from both the old and an intermediate fit.

| Selection | SplitMix64 seeds | Inputs | Before | After |
|---|---|---:|---:|---:|
| Last addition | 4751 | 25,433 | 22 | 0 |
| Two sums | 4752–4754 | 25,954 | 12,194 | 0 |
| Mixed | 4750 | 4,194,304 | 0 | 0 |

### Intel logarithm table correction (2026-12-27)

Replaying the nine rows above on INTEL-6-60 gave the same processor
answers as on INTEL-6-207. In the eight table cases the correction to
the linear term put the reduced logarithm close to a 64-bit midpoint.

Let z be the rounded 64-bit quotient (m − c) / RN64(m + c), c the
centre of the interval, L the 67-bit log2(e), and s = cut67(2 L z).
Use w = cut67(z²). Approximate 2 log2(e) (atanh(z) − z) by z³ P(z²)
with P quadratic. Minimising maximum absolute error on |z| ≤ 1/128
and rounding to 67 bits gave the starting values. The [inner sums](#inner-logarithm-sums-on-intel-6-60-2026-12-27)
exposed errors in both higher coefficients. Use Horner steps with products cut to 67 and
sums rounded to 64 bits. Form RN64(s + cut67(z cut67(w P(w)))).

To test this, move x by the local slope of the correction so its
sum with s approaches a midpoint. Choose y so the two roundings
give distinct results. Working back from these choices on 17,873
inputs gives compatible bounds for P in z². Using s² instead had
errors on both sides of the bounds. All eight table rows now agree.

Fresh INTEL-6-60 checks count a row if any of RN, RD, RU or RZ differs.
SplitMix64 seed 270002 targeted the midpoints above, seed 270001 mixed
near-one, small, table and wide exponents with signed y across normal
exponents. Before is ca15448818.

| Instruction | Selection | Inputs | Before | After |
|---|---|---:|---:|---:|
| FYL2X | Midpoints | 4,755 | 330 | 0 |
| FYL2XP1 | Midpoints | 27,245 | 1,966 | 0 |
| FYL2X | Mixed | 2,097,152 | 0 | 0 |
| FYL2XP1 | Mixed | 2,097,152 | 0 | 0 |

### Intel logarithm coefficients near one (2026-12-27)

The first review row changes when the odd half of the series rounds
the other way. Its unrounded value is about 0.00023 of a 64-bit unit
above the old midpoint. Moving the operand toward a midpoint of each
half separately gives many more such cases. Keep an operand when the
two choices change the 67-bit logarithm, then choose y so the final
multiplication distinguishes them.

For each choice, invert the last multiply and add. At a tie include
the midpoint on the side with an even low bit. Take the next allowed
67-bit product if the inequality is strict. Divide by the fourth power
and repeat through the previous sum. The result bounds a linear
combination of two coefficients. With the first two coefficients held
fixed the bounds change coefficients 3, 4 and 5 (counting from zero).
These first probes allowed a range for coefficient 5. A later
[review](#inner-logarithm-sums-on-intel-6-60-2026-12-27) found a
counterexample inside the range. The arithmetic steps have not changed.

A first trial left 1 difference among 80,904 new midpoint inputs.
That case and further probes narrowed coefficient 4 to a single
67-bit value with the others held fixed. The following independent
INTEL-6-60 checks count a row if any of RN, RD, RU or RZ differs.
The mixed set uses the table check's distribution (seed 272100).
Seeds 272101 and 272102 aim for the even and odd halves respectively.

| Instruction | Selection | Inputs | Before | After |
|---|---|---:|---:|---:|
| FYL2X | Near-one midpoints | 40,250 | 87 | 0 |
| FYL2XP1 | Near-one midpoints | 40,054 | 75 | 0 |
| FYL2X | Mixed | 2,097,152 | 0 | 0 |
| FYL2XP1 | Mixed | 2,097,152 | 0 | 0 |

All nine review operands now agree. As controls, increasing the
constant coefficient of each polynomial by one 67-bit unit in a
test copy produced 340 differences on the 32,000 table probes and
41,851 on 80,000 probes of the near-one even half.

### Inner logarithm sums on INTEL-6-60 (2026-12-27)

Reviewing c8f57c960 on INTEL-6-207 exposed four further table cases
and one near-one case. All five gave the same processor answers on
INTEL-6-60. The earlier tests aimed at the correction's addition to
the linear term. They left room for errors further inside the series.

For the table, put H = b + wc and G = a + w RN64(H), with products
cut to 67 bits. Aim first at G and the addition to the linear term
together. Solve for H at a midpoint to constrain the highest term.
Substituting w = (H − b)/c makes the continuous G quadratic in H.
In units of their last bits dG/dH is close to 7/5. Every fifth
midpoint of H therefore moves G by almost seven units. Invert this
quadratic for each residue, then test the feasible reduced arguments,
table centres and multipliers through the rounded model. Near one,
solve for a midpoint of the outer sum of each half and step through
successive crossings predicting the inner sum's phase.

With a fixed, the joint bounds on b and c leave changes of +8 and
+7,956 units on their respective 67-bit grids. At b + 8 the interval
for the change in c lies within (7955.824, 7956.073). For the odd
half near one the last change lies within (−206.829, −205.995),
leaving −206 units. On 124,431 selected inputs we tried moving
each of the nine coefficients up and down one unit with all others
fixed. All 18 changes were detected. The portable regression includes
a witness for each direction. These are conditional bounds.

Fresh SplitMix64 seeds 5612–5615 target the table sums and 5412–5416
the near-one sums. Seed 5611 uses the mixed distribution above.
A row counts once if any of RN, RD, RU or RZ differs. Before is
c8f57c960. The original 605,331 questions also replayed with zero
differences before and after.

| Instruction | Selection | Inputs | Before | After |
|---|---|---:|---:|---:|
| FYL2X | Table | 1,845 | 281 | 0 |
| FYL2XP1 | Table | 9,159 | 1,323 | 0 |
| FYL2X | Near one | 15 | 2 | 0 |
| FYL2XP1 | Near one | 145 | 18 | 0 |
| FYL2X | Mixed | 2,097,152 | 0 | 0 |
| FYL2XP1 | Mixed | 2,097,152 | 0 | 0 |

### The near-one fourth power on INTEL-6-60 (2026-12-27)

Probing FYL2XP1 led to 69 FYL2X counterexamples near one. For example, with
`y = 3fff:b49410d8eb5f6b36` and `x = 3fff:88b5bfb126c5e324` under RD the
processor gives `3ffc:8933e6ae60af6bf0`. The old model gave
`3ffc:8933e6ae60af6bf1`. Replaying all 69 with the capture instruction
sequence confirmed the discrepancies.

For the six-term polynomial near one let `w = RN64(s trunc64(s))` as before.
Use `v = cut67(w w)` as the fourth power in both Horner chains and form the
odd contribution with one product `cut67(v odd)`. The other contribution is
`cut67(w even)`. Round the sum to 64 bits. Varying y distinguishes adjacent
67-bit logarithms. Inputs near either half's rounding midpoint give intervals
for its three coefficients. The new coefficients satisfy these probes,
including 19,930 FYL2XP1 cases targeting the even half. The former 64-bit
fourth power missed 980 of those 19,930 with the new coefficients.

Fresh measurements count a difference in any of RN, RD and RU. Starting
from 3,000,000 SplitMix64 draws (seed `0x8b02`) on the two sides of one,
move x toward a midpoint of the even half using its slope. Retain inputs
where the two choices give different 67-bit logarithms and draw y separately
(seed `0x8b03`, exponents -8 through 7, both signs). Of 9,972 such rows,
954 differed before and 0 after. On the 2026-12-27 capture distribution,
0 of 8,388,608 fresh rows differed before or after (seeds `0x8b04` and
`0x8b05`, 4,194,304 each).

### The model before 2026-12-25

`Soft-Intel` and `Hybrid-Intel` answer FYL2X as log2(x) cut toward zero to 67 bits, times y
exactly, rounded once under the rounding control (calc-func `soft87::intel::ext_fyl2x`; the form
lane fsp1 fitted to probe results, dc-as2q1). From 7/8 to 9/8 (the near-1 path, dc-gj1cr.5) the
67-bit value is, with f = x - 1: below 2^-32 in magnitude `f * L68` cut to 67 bits plus the exact
`log2(x) - f log2(e)`, cut to 67 bits (`L68` = log2(e) rounded to 66 to 70 bits, one value);
from 2^-32 up `ln x` times log2(e) cut to 67 bits, cut to 67 bits (`soft87::fyl2x_intel`;
`VALUE-near-one-*` below). The tables below are from before that change except where noted.

| Id | Set | Intel model equal of rows | Exact rounding |
|---|---|---|---|
| `X87.FYL2X.INTEL-6-60.VALUE-model-chain` | `chain-ln` (FLDLN2 times log2 of a binary64, as LN calls it); `chain-log10` | 4,096 of 4,096; 4,096 of 4,096 | 3,848; 3,846 |
| `X87.FYL2X.INTEL-6-60.VALUE-model-random` | `random` under 133f; under 173f, 1b3f and 1f3f | 4,092 of 4,096; 4,096 of 4,096 each | 3,850; 3,835 each |
| `X87.FYL2X.INTEL-6-60.VALUE-model-walk` | `walk` (y = 1; x from 0.75, just above 1, 1.4 and 10) | 4,000 of 4,096: 21, 57, 13 and 5 rows missed per centre | 3,762 |
| `X87.FYL2X.INTEL-6-60.VALUE-model-test` | calc-func test `fyl2x_models_against_this_processor`: 20,000 operands, half random, half as LN calls it | 19,990 to nearest, 19,996 toward zero | 18,727; 18,769 |
| `X87.FYL2X.INTEL-6-60.VALUE-model-witnesses` | The 113 LN witnesses read from Excel on the AMD machine | differs on exactly the 13 inputs where the Intel hardware does | differs on 18 |

Open: the 4 random and 96 walk rows left lie where x is close to a power of two times 1 (three of
the four random misses have x between 0.82 and 0.93, the fourth 1.00018 x 2^30). The logarithm's
core near 1 is not yet the hardware's (dc-gj1cr.5).

### FYL2X map on INTEL-6-60 (dc-gj1cr.5)

`x87-atlas map` (sets `x87-map/1`, map.rs): 4,194,304 rows per call shape of calc-func, each
under RN, RD and RU, digests per 65,536-row chunk. `map-ln` and `map-log10`: FLDLN2 or FLDLG2
times log2 of a positive binary64 with exponent -1022 to 1023; `map-pow`: a binary64 y with
exponent -30 to 10, either sign, times log2 of such an x.

| Id | Set | Intel model equal (RN; RD; RU) | Exact rounding (RN; RD; RU) |
|---|---|---|---|
| `X87.FYL2X.INTEL-6-60.VALUE-map-ln` | `map-ln` | 4,194,159; 4,194,156; 4,194,156 (before the near-1 path 4,194,077; 4,194,098; 4,194,098) | 3,931,726; 3,931,958; 3,931,958 |
| `X87.FYL2X.INTEL-6-60.VALUE-map-log10` | `map-log10` | 4,194,181; 4,194,162; 4,194,162 (4,194,132; 4,194,098; 4,194,098) | 3,932,367; 3,931,921; 3,931,921 |
| `X87.FYL2X.INTEL-6-60.VALUE-map-pow` | `map-pow` | 4,194,169; 4,194,185; 4,194,185 (4,194,105; 4,194,109; 4,194,109) | 3,931,859; 3,932,736; 3,932,736 |

Before the near-1 path (dc-gj1cr.5, lane x87b) the model's misses were not spread evenly: of the 227 `map-ln` rows it misses under RN, 128 have x
in [1/2, 2) (two of the 2,046 binades drawn, about 4,100 rows: 3% of them), 99 lie in the other
2,044 binades; the hardware is one unit below the model on 163 and above on 64. The near-1 path
below (7/8 <= x < 9/8, about 770 of the map's rows) holds 110 of the 227; of `map-log10`'s 172
misses 87, of `map-pow`'s 199 misses 98. So the cut-67 form
holds where log2 x is at least 1 in magnitude and breaks where the logarithm's core is the whole
result. Near x = 1 the walks (`deep --rows`, exact interval ends) are explained neither by one error
before a cut at 66 or 67 bits, nor by `(x - 1) * P` with P and the product cut to 66 to 68 bits
(best 1,364 of 1,536 rows), nor by `s = (x - 1)/(x + 1)` rounded to 65 to 69 bits times a log2(e)
of 64 to 70 bits (best 346 of 384), nor by F2XM1's form `(x - 1) * C` cut to 66 to 68 bits plus the
exact higher-order part (best 824 of 1,024), nor by `ln x` rounded to 64 to 68 bits times a log2(e)
of 64 to 68 bits, cut or rounded to 66 or 67 bits (best 459 of 512): the shape there is open
(dc-gj1cr.5). On rows whose RD and RU results agree the 67-bit internal value is known exactly
(4,069 such rows of eight walks at x - 1 = +-2^-6, +-2^-10, +-2^-20, +-2^-40): it lies 0.02 to
0.36 ulp below log2 x, so what is cut to 67 bits is already 0 to about 0.2 ulp low, varying from
row to row; `(x - 1)` times log2(1 + r)/r cut or rounded at 62 to 70 bits, then cut or rounded
at 66 to 68 bits, gives at most 3,581 of those 4,069 values, and log2 x scaled by `s_W / s` for
`s = (x - 1)/(x + 1)` cut or rounded at 63 to 70 bits at most 3,411. Over 40,000 random operands
in [7/8, 9/8) (4,995 pinned): the internal value minus log2 x averages -0.18 ulp, lies in
(-0.375, 0], and does not depend on where x - 1 or the result sits in its binade, on the side of
1, or on whether the result's exponent is that of x - 1 or one above: the size of a cut at 66 bits
followed by one at 67. `(x - 1) * C'` cut at 65 to 67 bits (on the result's or its own grid) plus
the exact higher-order part, then cut at 67, fits about half (2,538 of 4,995 at best). What is known there: the internal value has 67 significant bits at the result's
exponent near 1 as everywhere (rows whose RD and RU results agree, i.e. an internal value on the
64-bit grid: 1 in 8.15 far from 1, 1 in 8.06, 8.01 and 7.98 for x - 1 of 2^-1 to 2^-16, 2^-17 to
2^-32 and 2^-33 to 2^-64, against 1 in 8 for a 67-bit value), but what is cut to 67 bits carries a
second error that changes from row to row: under one error per walk about 380 of each walk's
4,096 rows must be dropped (cut or round at 67 bits alike). As LN calls the instruction
(`FLDLN2`, a binary64 x; 10,000 operands per band): x in [1/2, 3/4) the model equals 5,002 of
5,018 (exact rounding 4,722), [3/4, 1) 4,635 of 4,982 (4,287), [1, 3/2) 4,738 of 4,928 (4,471),
[3/2, 2) 5,056 of 5,072 (4,812). Away from [1/2, 2) the cut-67 form with one error per walk leaves 0 to 69 rows of
4,096 per walk (deep walks, `--cut 3`, exact ends); an inner rounding of log2 of the significand
at 66 to 72 bits before adding the exponent only loses rows (5,099 of 5,120 at best, against 5,103
for the plain cut).

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.FYL2X.INTEL-6-60.EDGE-near-one` | With y = 1, FYL2X has a separate path for 7/8 <= x < 9/8: there the error windows of 256-operand walks are about [-0.35, -0.02] ulp below 1 and [-0.31, -0.05] above, and the cut-67 model equals 87 to 89% of rows; just outside, the windows are the cut-67 signature [-0.13, 0] and the model equals 98 to 99.8%. 2,048 operands on each side of 7/8 and of 9/8: from 7/8 up and below 9/8 the windows are [-0.331, -0.046] and [-0.334, -0.057] (model 1,784 and 1,805 of 2,048), below 7/8 and from 9/8 up [-0.193, 0.059] and [-0.216, 0.098] (1,992 and 1,958) | measured | `intervals` on 1,024 walks of 256 across [1, 2), 512 across [3/4, 1), and the two edges |
| `X87.FYL2X.INTEL-6-60.VALUE-near-one-tiny` | With y = 1 and abs(x - 1) below 2^-37, the 67-bit value is `f * L68` cut toward zero to 67 bits (on its own binade) plus the exact `Q = log2(x) - f log2(e)`, cut to 67 bits: 45,022 of 45,024 random operands under RN, RD and RU together (the two misses at 2^-38). `L68` is log2(e) rounded to nearest at 66, 67, 68, 69 or 70 bits (one value, `0xB8AA3B295C17F0BBC * 2^-67`, the same rule as F2XM1's ln 2); exact log2(e) gives 43,176, at 72 bits 43,348 | measured | `intervals` on 100,000 operands with abs(x - 1) log-uniform from 2^-63 to 2^-4 (lane x87b) |
| `X87.FYL2X.INTEL-6-60.VALUE-near-one-noise` | Above 2^-37 a further error joins that form: rows it misses per binade of abs(x - 1) (about 1,650 each) 2, 0, 3, 11, 46, 146, 333 from 2^-38 to 2^-32 (growing about as the square of x - 1 in 67-bit units, so about as its cube in value), then about 19% everywhere up to 1/8 (81% of the band's rows under all three control words). Relative to that form the missing error is about one unit at 67 bits, one-sided (the value lower), and independent of the 67-bit fractions of `f * L68`, of Q and of their sum (300,000 band rows). Not it: a cubic-term correction (best coefficient 0); Q from x - 1 cut or rounded to 24 to 40 bits; `f * L` cut at 64 to 68 bits on its own, the result's or the exponent sum's grid; the two terms cut on the result's grid (65 to 77%); f times `log2(1 + f)/f` cut at 63 to 69 bits (79%); an intermediate cut after the second-order term (`cut67(cut68(cut67(f L) - L f^2/2) + rest)`, 87.8%). `ln x` times log2(e) cut to 67 bits (log2(e) - 0.95 units of its 67th bit), cut to 67 bits, does best from 2^-32 up (86.3%) and is the model there. Tried later and not landed: from 2^-32, `f * L68` cut to 67 bits plus the second-order term `-log2(e) f^2/2`, that sum cut to 67 bits, then the rest added and cut (the higher-order part cut on the result's grid gives the same counts): about 1.5 points better than `ln x` times the cut log2(e) on 29,687 rows from 2^-32 (26,023 against 25,585 under the three control words; 383,232 against 381,769 of the 400,000 band rows under RN), but the deep walks churn (gains 5,564, loses 5,071) and the map moves by a few rows either way: a second fit, not the structure. It does not explain the growth from 2^-36, where it is worse than the exact sum | measured | same; 400,000 random operands of [7/8, 9/8) (scripts in lane x87b's run folder) |
| `X87.FYL2X.INTEL-6-60.VALUE-near-one-model` | The model with the near-1 path: 400,000 random operands of [7/8, 9/8), y = 1: 381,769 under RN (cut-67 form 351,503), 345,236 under the three together (262,470); 100,000 with abs(x - 1) log-uniform from 2^-63: 97,697 under RN (91,538); 100,000 just outside the band unchanged (98,406). Deep walks 999,432 -> 1,035,263 of 1,048,576 (gains 41,375, loses 5,544, listed per walk in `fyl2x-near1-deep-lost.tsv`); canary `walk` 4,000 -> 4,057 (133f), 4,009 -> 4,066, 3,991 -> 4,053; `random` 4,092 -> 4,093 under 133f and 4,096 -> 4,095 under 173f, 1b3f and 1f3f (one row: x = 0.9923, y = -0.116); `special` unchanged; test `fyl2x_models_against_this_processor` 19,990 -> 19,994 to nearest, 19,996 -> 19,998 toward zero; the map (table above) gains 94, 75, 75 / 69, 77, 77 / 78, 87, 87 rows and loses 12, 17, 17 / 20, 13, 13 / 14, 11, 11 (`fyl2x-near1-map-lost.tsv`) | measured | `intervals`, deep, canary (lane x87b) |
| `X87.FYL2X.INTEL-6-60.VALUE-table-hint` | From 9/8 to 2 the windows widen at the start of many 1/64 intervals of x (to about [-0.2, +0.1] at 1.125, 1.156, 1.188, 1.25, 1.313, 1.406): a table-based reduction is likely there; its spacing is not yet fixed (mean error per 1/32, 1/64 or 1/128 interval shows no step beyond noise) | inferred | same scan |
| `X87.FYL2X.INTEL-6-60.VALUE-absolute-error` | From 9/8 to 2 (y = 1) the error beyond the 67-bit cut has a fixed absolute size: on rows whose RD and RU agree, the internal value minus log2 x averages -0.054, -0.059 and -0.062 ulp in the result binades 2^-3, 2^-2 and 2^-1 (the cut's own -1/16) and reaches +1.16, +1.20 and +0.68 units of 2^-69 above it (+0.145, +0.075, +0.021 ulp: halving per binade). So log2 x passes through a fixed-point stage before the cut. Rounding or cutting log2 x on an absolute grid of 2^-66 to 2^-70 before the cut fits fewer rows than the plain cut when all three results are scored (12,000 rows; plain cut 1,440 of 1,560, 3,324 of 3,460, 6,886 of 6,980 per binade); only the RD = RU rows alone seemed to favour 2^-66, a bias of that subset | measured | 48,000 random operands in [9/8, 2) (`intervals`) |

### Holdout on INTEL-6-60 (dc-gj1cr.5, dc-gj1cr.4)

`map --seed 0x69c59f66 --rows 1048576` (`holdout-69c59f66.tsv`; the seed is the id of commit
69c59f66f, which froze the F2XM1 model; the FYL2X model was frozen at 40b7c708f): 2^20 fresh rows
per call shape under RN, RD and RU. Neither model is exact; the counts carry over from the map.

| Id | Set | Intel model equal (RN; RD; RU) | Exact rounding (RN; RD; RU) |
|---|---|---|---|
| `X87.FYL2X.INTEL-6-60.VALUE-holdout` | `map-ln`; `map-log10`; `map-pow` | 1,048,517; 1,048,530; 1,048,530 / 1,048,514; 1,048,529; 1,048,529 / 1,048,524; 1,048,512; 1,048,512 | 983,135; 982,972; 982,972 / 982,884; 982,967; 982,967 / 982,318; 983,282; 983,282 |
| `X87.FYL2X.INTEL-6-60.VALUE-holdout-near-one` | `map-ln`; `map-log10`; `map-pow` with seed 0xf0ee5d58 (the id of f0ee5d58e, which froze the near-1 path; `holdout-f0ee5d58.tsv`) | 1,048,546; 1,048,535; 1,048,535 / 1,048,534; 1,048,529; 1,048,529 / 1,048,555; 1,048,545; 1,048,545 | 983,117; 983,204; 983,204 / 982,961; 982,947; 982,947 / 982,963; 982,961; 982,961 |
| `X87.F2XM1.INTEL-6-60.VALUE-holdout` | `map-exp`; `map-pow2` (the cut form of 69c59f66f) | 1,046,901; 1,046,907; 1,046,982 / 1,046,883; 1,046,869; 1,046,915 | 942,491; 943,722; 941,665 / 942,436; 943,619; 943,607 |
| `X87.F2XM1.INTEL-6-60.VALUE-holdout-q64` | `map-exp`; `map-pow2` with seed 0x6e194bbd (the id of 6e194bbd8, which froze the t + Q64 form; `holdout-6e194bbd.tsv`) | 1,047,939; 1,047,854; 1,047,882 / 1,047,857; 1,047,930; 1,047,915 | 942,280; 943,880; 941,823 / 942,634; 942,922; 942,878 |
| `X87.F2XM1.INTEL-6-60.VALUE-holdout-table` | `map-exp`; `map-pow2` with seed 0x21ed2da9 (the id of 21ed2da98, which froze the centred table; `holdout-21ed2da9.tsv`) | 1,048,372; 1,048,377; 1,048,393 / 1,048,410; 1,048,409; 1,048,395 | 942,827; 943,449; 941,294 / 942,252; 942,922; 942,941 |

## The AMD model of FYL2X (dc-gj1cr.5)

On dna-firehorse (AMD-23-1, stepping 2, CPUID `00800f12`, microcode `0x1000065`),
holding x fixed and varying y in [1, 2) makes the RN, RD and RU results bound the
logarithm before multiplication. With 96 choices of y for each x, the resulting
intervals admit a 68-bit value for all 2,471 operands in a range and near-1 sample,
and 1,299 of those intervals admit a 67-bit value. The 2,980 exponent-shift cases
also all admit a 68-bit value. Within each result binade, changing the integer
part of the logarithm preserves the recovered fractional part of that result for
the 11 significands examined.

Reduce x to f × 2^k with f near 1, using sqrt(2) as the significand boundary. With
z = (f − 1)/(f + 1), the model rounds k + 2z log2(e) to nearest-even at 68 bits,
adds the higher-order part of log2(f), and rounds again to 68 bits. The two-step
form matches 2,967 of 2,969 nonzero-k intervals in the exponent-shift sample. For
k = 0 the model first rounds z and log2(e) to 68 bits and uses the same two-step
sum. This gives 795 of 825 intervals with k = 0 across the two samples, with
log2(e) = `0xB8AA3B295C17F0BBC × 2^-67`. This path covers the reduced interval
around 1. On the two sides of 7/8 and of 9/8, respectively, the model matches
2,041 / 2,039 and 2,038 / 2,037 of 2,048 nearest results. The 68-bit logarithm
is multiplied by y exactly and the instruction rounds the product under RC.

The deep walks improve from 1,014,411 to 1,045,250 of 1,048,576. The RN canary
counts improve from 4,010 to 4,095 (random), 3,950 to 4,071 (walk), 4,016 to 4,096
(LN) and 4,014 to 4,096 (LOG10), of 4,096 each. The held-out seed `1131630823`
was drawn after the model was frozen. Of 1,048,576 map inputs per shape and
rounding mode, it matches 1,048,495 / 1,048,504 / 1,048,504 for LN,
1,048,495 / 1,048,510 / 1,048,510 for LOG10 and 1,048,516 / 1,048,491 / 1,048,491
for POWER (RN/RD/RU).

| 4,194,304 operands per map shape | Exact rounding RN | AMD model RN |
|---|---:|---:|
| LN | 4,106,958 | 4,193,949 |
| LOG10 | 4,107,164 | 4,193,983 |
| POWER | 4,107,225 | 4,193,970 |

The operands that moved away from the hardware are listed in
`hosts/dna-firehorse/fyl2x-*-lost.tsv`. They reflect the approximation that
still remains in the leading term and its correction (dc-gj1cr.5).

Soft-AMD improves from 95 to 113 of 113 pinned Excel LN witnesses. Touchstone
re-read the 18 pinned differences and nine additional inputs before and after
the model change on Excel 16.0.20625.20142 (Ryzen 7 4800H). All 27 Excel answers
were unchanged, and the model improved from 7 to 25 matches. The two remaining
LN inputs are `3fe4fa6a0f593480` and `3ff5e98131bc5653`. The calculation residuals
and the remaining low-bit evaluation of the logarithm belong to dc-gj1cr.5.

The corrected logarithm rounds z and its product 2z log2(e) to nearest
at 68 bits for every k, then rounds the sum with k. For tiny `|x − 1|` at or
below 2^-38, the linear term alone matches all 5,208 distinguishing RN probes
with z rounded at 68 bits. Rounding z at 67, 69 and 96 bits matches 3,043,
4,091 and 4,076 of those probes. On 246 nonzero-k probes where rounding
the linear product separately changes the prediction, the separate rounding
matches 235 and the combined evaluation matches two.

The correction is z³ P(z²), evaluated by nearest-even steps at 68 bits.
The degree-nine polynomial in z² was fitted from 129 adjacent-significand
windows. It matches the recovered logarithm on 16,474 of 16,512 window
intervals, up from 14,326 for the exact correction. The final addition is
rounded to nearest at 68 bits. The final product with y is exact before
the instruction applies RC.

| Set | Rows | Initial split model RN/RD/RU | Polynomial correction RN/RD/RU |
|---|---:|---:|---:|
| Deep walks | 1,048,576 | 1,045,250 (RN) | 1,048,546 (RN) |
| Map LN | 4,194,304 | 4,193,949 / 4,193,992 / 4,193,992 | 4,194,302 / 4,194,300 / 4,194,300 |
| Map LOG10 | 4,194,304 | 4,193,983 / 4,194,008 / 4,194,008 | 4,194,302 / 4,194,300 / 4,194,300 |
| Map POWER | 4,194,304 | 4,193,970 / 4,193,984 / 4,193,984 | 4,194,303 / 4,194,300 / 4,194,300 |
| Canary random | 4,096 | 4,095 (RN) | 4,096 (RN) |
| Canary walk | 4,096 | 4,071 (RN) | 4,092 (RN) |

Canary LN and LOG10 each keep all 4,096 RN matches. Post-freeze seed
`232364839` gives 1,048,575 / 1,048,576 / 1,048,576 for LN,
1,048,576 / 1,048,576 / 1,048,576 for LOG10 and
1,048,575 / 1,048,575 / 1,048,575 for POWER (RN/RD/RU of 1,048,576).
All 115 stored Excel LN answers now match Soft-AMD. The repeated live
sample improves from 25 to 27 matches.

The change loses 20 deep, 13 map and 3 canary observations. These results
fall at the remaining correction's rounding midpoints, with the rows listed
in `hosts/dna-firehorse/fyl2x-correction-*-lost.tsv`.
The normal-operand differences remain with dc-gj1cr.5. Special extended
results and encodings remain with dc-r8tc9.

Refitting the same polynomial and rounding `P(z²) × z² × z` once at 68 bits
improves the deep walks from 1,048,546 to 1,048,555 of 1,048,576 under RN.
The full maps have 23 differences in 37,748,736 results across RN/RD/RU,
down from 29. After the refit the LN map matches 4,194,303 / 4,194,300 /
4,194,300, LOG10 4,194,302 / 4,194,300 / 4,194,300, and POWER 4,194,304 /
4,194,302 / 4,194,302, of 4,194,304 per mode. Random, walk, LN and LOG10
canary RN counts remain 4,096 / 4,092 / 4,096 / 4,096 of 4,096.

On post-freeze seed `136742973`, LN matches all 1,048,576 per mode,
LOG10 matches 1,048,576 / 1,048,574 / 1,048,574, and POWER matches
1,048,576 / 1,048,575 / 1,048,575. The adjustment moves one full-map,
six deep, two canary and two holdout rows away from the measured result.
The changed correction crosses a rounding boundary on each row. The
loss lists and the native results are `hosts/dna-firehorse/fyl2x-poly0-*.tsv`.
All 115 stored Excel LN answers still match, and all 27 live answers were
stable on re-read. Normal-operand residuals remain with dc-gj1cr.5.

Changing the input exponent while keeping the reduced significand fixed
gave 3,517 variable-multiplier readouts across 135 significands. The
leading term leaves a common correction interval across the exponent shifts
for every significand. The model matches 3,433 recovered 68-bit logarithms,
with 43 one unit low and 41 one unit high in magnitude. Widening or truncating
the polynomial output before forming the correction gave 22 to 26 full-map
differences against the current 23. Each variant matched 1,048,553 deep walk
results against the current 1,048,555 and had ten differences on seed
`88281576` against the current eight.

With Horner's products and sums carried at the software float's full precision,
the 68-bit square, the completed correction, and the final logarithm retain
their established rounding. The wider Horner evaluation reduces misses from
184 to 168 in 10,027,008 normal results on seed `994931883` and from 828 to
806 in 6,899,730 results near 1 on seed `4147934330`. Deep walks improve
from 1,048,555 to 1,048,558 matches of 1,048,576. Map seed `2288041403`
has 14 misses both ways across 37,748,736 observations. The 128 raw, two
deep and three map losses arise when the correction moves across a rounding
boundary. See `hosts/dna-firehorse/fyl2x-wide-horner-lost.tsv`.

Touchstone Excel 16.0.20625.20142 returned the same 27 LN results before and
after, all matched by both models. A reciprocal-pair probe matched all
828,876 native results at 69,073 pairs with the same rounded reduced
magnitude, supporting one correction for both signs. The residual
normal-operand calculation remains in dc-gj1cr.5 and extended exceptions
remain in dc-r8tc9.

### A rational correction for AMD FYL2X (dc-gj1cr.5)

The current model uses `log2(f) = 2 log2(e) atanh(z)`, where
`x = f × 2^k`, `1/√2 ≤ f ≤ √2` and `z = (f − 1)/(f + 1)`.
Write R for nearest-even rounding to 68 significant bits. With z rounded
by R, the model computes

```
w = R(z × z)
A = R(z × R(2 log2(e)))
N = R(R(A × w) × P(w))
L = R(R(k + A) + R(N / Q(w)))
```

P is cubic and Q is a monic quartic. Each Horner product and addition
rounds separately by R. The correction reuses A before the addition of k.
The final product y × L is exact before rounding under RC. The coefficients
are in `soft87::FYL2X_AMD_P` and `FYL2X_AMD_Q`.

The degrees follow from approximating `atanh(z)/z` by `1 + w P(w)/Q(w)`.
An initial rational approximation missed more measured results than the
old polynomial. To separate the effects of rounding P and Q, I used
adjacent x significands and chose y so that two candidate logarithms a
step apart gave different FYL2X results. The returned words on
dna-firehorse (AMD family 23, model 1, stepping 2) showed two periodic
rounding errors as w varied. Their rates gave the slopes of P and Q.
Differences in phase at w near 3/256, 5/256 and 7/256, with offsets
doubling from 2^-45 to 2^-9, constrained the higher coefficients.
The smooth ratio constrained the two constants.

With these initial coefficients, forming the numerator as above missed
115 of 222,187 inferred logarithms. The other 14 orders of products and
division tried missed at least 3,082 each. Bounding the rounded Horner
values over coefficient intervals and testing where the remaining
candidates differed resolved the low bits. Changing any one coefficient
to either adjacent 68-bit value changes a measured instruction result
from a match to a miss. This constrains the chosen form locally.
The final model matches all 222,187 inferred logarithms and a separate
294,655, plus all 12,582,912 raw comparisons on 3,145,728 new operand
pairs under RN, RD, RU and RZ (seed `0x6681f024e9872c33`).

| AMD FYL2X observations | Results | Previous misses | Current misses |
|---|---:|---:|---:|
| Canary random, walk, LN and LOG10 | 61,440 | 7 | 0 |
| Deep walks RN | 1,048,576 | 18 | 0 |
| Map LN, LOG10 and POWER, seed 1, RN/RD/RU | 37,748,736 | 23 | 0 |
| New operand pairs, four rounding controls | 12,582,912 | 1,348 | 0 |
| Canary special encodings (dc-r8tc9) | 13,254 | 5,096 | 5,096 |

For LN input `3fe6a1091fcc4d0b`, the old RN result
`bffdb168a92b97c7ec00` is a binary64 midpoint. The measured result is
`bffdb168a92b97c7ebff`, which stores as `bfd62d152572f8fd`.
Worksheet Excel 16.0.20625.20206 on a Ryzen 7 4800H confirmed 103
Soft-AMD differences on new inputs twice. The corrected model matches
all 132 worksheet results in this selection (29 previously), with no
refusals. The 103 corrections comprise 28 LN, 4 ACOTH, 20 LOGEST,
16 BINOM.DIST, 18 POISSON.DIST and 17 GAMMA.DIST results.

## The Intel model of F2XM1 (dc-gj1cr.4)

For magnitudes below 1/4, `Soft-Intel` and `Hybrid-Intel` use
`C = 0xB17217F7D1CF79ABC * 2^-68`. Below 2^-68 the result is the rounded product x C.
Otherwise t is x C cut to 67 significant bits. Multiply t by its 64-bit rounding (ties
away from zero) and cut to 67 bits to get z. Evaluate the odd and even parts of the
degree-12 series separately in z, cutting products to 67 bits and rounding sums to
64. Add the combined tail to z/2, round to 64 bits, then add to t under the requested
rounding control. The first fit was on INTEL-6-207, refined below on INTEL-6-60.
This replaces the 68-bit factor in `VALUE-q64-68`.

On INTEL-6-60, fresh seed `0x4a271`, 4,194,304 full-significand operands with random sign
and exponent uniform from -5 through -3 (SplitMix64, significand drawn before sign).
Differences from the instruction fell from 6,667, 6,694 and 6,500 to 0, 0 and 0 under
RN, RD and RU. Counting a row once if any mode differs, 19,861 before and 0 after.
On the 100,000 rows below 1/4 of seed 20261227, 114 before and 0 after. The two Intel
hosts agreed byte for byte on all 200,000 F2XM1 rows of that seed.

From 1/4 to 1, `f2xm1_table64` uses centred intervals of width 1/64 below 1/2 and
1/32 above it. At the two integer endpoints, use a power of two minus one
without any discarded bits. Above 1 in magnitude, a finite operand comes
back unchanged (`RANGE-outside`). Both endpoints had differed under directed
rounding. Testing both signs of the powers of two from 2^-68 through 1 under
RN, RD and RU gave 2 differing rows before and 0 after out of 138. In a
separate test of behaviour beyond the documented range on INTEL-6-60,
65,536 of 65,536 fresh rows differed before and 0 after (SplitMix64 seed
`0x4a28a`, both signs, 1 to 2^48 significand steps beyond 1).

### Refining the small exponential coefficients (2026-12-27)

A longer test of the initial series (seed `0x4a273`, same distribution as
`0x4a271`) differed on 1 of 16,777,216 rows. At `bffc:aa2456d13b9f542e`
the odd polynomial is within 0.00019 of a 64-bit rounding midpoint, and
both the next sum with z/2 and the final sum are ties.

At a midpoint, evaluate the remaining steps for each adjacent 64-bit
value. When the two results differ, the instruction gives an inequality
for the polynomial. Work backwards through the cut product and the
rounded sum at each Horner step to get a bound on the next coefficient.
For the inner steps, use the slopes of successive sums to choose inputs
close to several midpoints at once. Keep the leading coefficient of
each polynomial and constrain the other four on the 67-bit grid. This
gave 0 differences on 343,725 probes used for the refinement. The
intervals do not determine every bit of every coefficient.

Fresh INTEL-6-60 inputs after fixing the coefficients, counting a row
once across RN, RD and RU. Before is the initial 67-bit series.

| SplitMix64 seed | Selection | Rows | Before | After |
|---|---|---:|---:|---:|
| `0x4a28b` | successive midpoints, odd | 1,864 | 926 | 0 |
| `0x4a28c` | successive midpoints, even | 129 | 57 | 0 |
| `0x4a28d` | final Horner midpoint, odd | 75,674 | 987 | 0 |
| `0x4a28e` | final Horner midpoint, even | 4,007 | 1,149 | 0 |
| `0x4a28f` | uniform magnitudes [1/32, 1/4), both signs | 16,777,216 | 5 | 0 |

### Table correction on INTEL-6-60 (2026-12-27)

Write x as the signed interval centre plus r. As before, T is 2 raised to the signed
centre minus 1, rounded to 67 bits. P is 1 + T rounded to 64 bits. With RN for nearest
even at 64 bits and cut for truncation to 67 bits the result before the final rounding is
`T + cut(P * RN(RN(t + E) + O))`. Here `t = RN(r C)`, `z = cut(t t)`,
`E = cut(z RN(1/2 + cut(z H)))` and `O = cut(t cut(z G))`. H is linear and G quadratic
in z. Each Horner step rounds the sum of a coefficient and a cut product.

The jumps of the answers as the correction crosses a rounding midpoint distinguish
the two additions. On 98 ties of the even term, the low bit before adding the odd
term predicts all 98 directions, the low bit after it only 50. The even term's error
oscillates with extrema near 0.595, 0.902 and 1 times the interval limit. With 1/2
fixed, the degree-six minimax approximation to cosh on ±0.01084 gives the two
coefficients (Remez). For the odd term, varying the centre with the same r exposed
97,188 rounding decisions close to midpoints. Inverting the two cut products gives
intervals for G. The three 67-bit coefficients are a fit inside those bounds. The
bounds leave room for other coefficients.

| Absolute input | Fresh rows | Differed before (RN, RD, RU) | Rows differing in any mode before | After, any mode |
|---|---:|---|---:|---:|
| [1/4, 1/2) | 2,098,250 | 6,427, 6,470, 6,450 | 13,618 | 0 |
| [1/2, 1) | 2,096,054 | 7,049, 6,922, 6,936 | 14,826 | 0 |

Seed `0x4a272`, same generator as above with exponents -2 and -1. On the 100,000
table rows of seed 20261227, 684 differed before and 0 after. In
`f2xm1_models_against_this_processor`, 0 of 20,000 differ to nearest and 0 toward zero.

### Earlier measurements

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.F2XM1.INTEL-6-60.VALUE-cut67` | From 2^-68 to 2^-16 in magnitude, every probe row is `e^t - 1` of `t = x * C` cut toward zero to 67 bits, rounded once: 26,000 of 26,000 random operands (400 per binade, both signs) under RN, RD and RU together. The constant and the cut were found on intervals: a 67-bit cut of the product fits 1,023 of 1,024 rows of four walks at 2^-12, a 68-bit cut 955, an unrounded product fewer | measured | `x87-atlas intervals` on the operands; deep walk rows (`deep --only F2XM1 --rows`) |
| `X87.F2XM1.INTEL-6-60.VALUE-tiny` | Below 2^-68 in magnitude the result is `x * C` rounded once, without the cut: 4,800 of 4,800 operands with exponent -80 to -69 under the three; the same operands give 1,411 of 3,600 for that form from 2^-68 up | measured | same |
| `X87.F2XM1.INTEL-6-60.VALUE-higher-terms` | With `e^t - 1` of the cut t taken exactly, the model misses a share that roughly doubles per binade from 2^-12 up (deep walks, rows equal of 65,536: 65,531 at 2^-12, 65,464 at 2^-8, 65,025 at 2^-5, 63,225 at 2^-3), with a residual symmetric about zero and about 2^-63.7 of `Q = e^t - 1 - t` in size: the higher-order part is formed in 64 bits (next line). With that form: 65,536 at 2^-11 to 2^-17, 65,535 at 2^-8, 65,475 at 2^-5, 65,280 at 2^-3. In [1/4, 1/2) the cut form gives 57,320 and the exact rounding 63,477: another path (a 1/64 table, below) | measured | deep walks |
| `X87.F2XM1.INTEL-6-60.VALUE-q64` | Below 1/4 the internal value is `t + Q64`, added exactly: t the cut product, Q64 a 64-bit number near `Q = e^t - 1 - t`. The share of rows whose RD and RU agree falls with x as that sum's last bit predicts (268 and 259 of 4,096 at 2^-3, 129 and 68 at 2^-4, 64 and 77 at 2^-5, 16 and 35 at 2^-6, 9 at 2^-8, 0 or 1 at 2^-12). On those rows Q64 is known exactly, and its error against Q follows the three bits of t below 64 bits as a sawtooth (mean -0.07, -0.18, -0.30, -0.42, +0.43, +0.31, +0.17, +0.06 of Q64's last place for those bits 0 to 7) and nothing in x: Q is formed from t rounded to 64 bits. `Q64 = t64 * R` rounded to nearest at 64 bits, t64 = t rounded to 64 bits with ties away from zero, R = Q / t cut to 67 bits, gives 1,332 of 1,397 such values (Q rounded once: 1,098; t64 with ties to even: 1,273); the rest lie within a few tenths of Q64's last place (R's own evaluation, open) | measured | deep walk rows; the Intel model uses this form since this commit |
| `X87.F2XM1.INTEL-6-60.VALUE-r-near-ties` | What `Q64 = t64 * R` leaves (R cut at 67 bits): over 400,000 random operands from 1/16 to 1/4 in magnitude (both signs) the model misses 2,902 rows (0.73%). On every miss `t64 * R` lies within 1/4 of Q64's last place from a rounding midpoint (2,296 within 1/16, 2,843 within 1/8), and the hardware's Q64 is one unit above the model's on 1,418 and below on 1,484: R carries an error of about one unit at 67 bits, of either sign, not a function of t alone (one smooth error before the cut is infeasible in 544 of 580 bins of t) and not of t64 - t. Forms that do no better: R cut or rounded at 65 to 80 bits (cut at 68 bits: 99,273 of 100,000, at 67: 99,218, exact R 99,057); R from x * C uncut or from x ln 2 (59,554 and 59,379 of 60,000, against 59,695); `t * P` with P cut or rounded at 64 to 68 bits and the product at 66 to 68; `t/2 + rest` with rest rounded at 60 to 67 bits from t or t64; `Q = t64 t/2 + t64 rest` with the second product rounded. A trap met on the way: Q64 on a grid fixed by the exponent sum (63 bits when the significands' product is below 2) fits all 11,017 pinned rows of that kind, but loses 2,300 of 100,000 rows when every row is scored; pinned rows favour coarser grids, so a grid is judged on all rows | measured | `intervals` on random operands (lane x87b, scripts in its run folder) |
| `X87.F2XM1.INTEL-6-60.VALUE-q64-68` | Below 1/4, R = (e^t - 1 - t)/t is carried at 68 bits (cut) and the product `t64 * R` is cut to 68 bits before it is rounded to nearest at 64 bits: Q64 = RN64(cut68(t64 * cut68(R))), then `t + Q64` rounded once. RN, RD and RU together (lane scripts) on 200,000 random operands of [1/16, 1/4): x87b's form (R cut to 67, the product rounded once) 198,521; this form 198,958; R cut to 69 bits 198,974, to 70 198,917, R unrounded with the product cut to 67 198,889 (the 68-bit pair chosen as one internal width, before the holdout); the product cut to 67 with R at 67 bits lower than x87b's form; R rounded or cut to 64 bits (a 64-bit operand) below 98,342 of the first 100,000 with any product rounding tried. Holdout (seed 0x87e1c001, drawn after the form was fixed): 200,000 operands of [1/16, 1/4) 198,530 -> 198,983 (gains 732, loses 279); further operands 100,000 of [1/256, 1/16) 99,848 -> 99,873, of [2^-16, 1/256) 99,995 -> 99,996. Soft-Intel equal to the hardware: deep walks 1,047,882 -> 1,047,949 of 1,048,576 (gains 199, loses 132); `map-exp` RN; RD; RU 4,193,601; 4,193,601; 4,193,621 -> 4,193,662; 4,193,699; 4,193,647, `map-pow2` 4,193,632; 4,193,633; 4,193,614 -> 4,193,706; 4,193,706; 4,193,658 of 4,194,304 (691 map rows lost over the six); canary `walk` 133f 4,089 -> 4,088, the rest unchanged. Lost rows: `f2xm1-q64-68-lost.tsv`. R's evaluation noise of `VALUE-r-near-ties` stays open: what is left is about 0.5% of [1/16, 1/4) | measured | `intervals`, deep, map, canary (lane x87e: f2_small.py, f2_small_hold.py in its run folder) |
| `X87.F2XM1.INTEL-6-60.EDGE-table-64` | From 1/4 to 1/2 in magnitude the instruction reduces x by a table at spacing 1/64: the error against the exact value jumps at every multiple of 1/64 of abs(x) (17/64 to 31/64, both signs) and inside each interval is one offset (from -0.061 to +0.058 ulp, different for +x and -x) with a drift of a few hundredths of an ulp across it and a jitter of about 0.02 ulp. The final value there is wider than 67 bits: 411 of 262,144 rows (1 in 638) have RD equal to RU, against 1 in 8 for FYL2X's 67-bit value. Exact table values with the cut-67 residual give 60,860 of 65,536 rows; tables rounded to 64 to 70 bits do no better (best 15,196 of 16,384); and `S_j + P_j * (e^t - 1)` of `t = r * C` cut to 67 bits with S_j and P_j free is infeasible on every interval tried (j = 16, 17, 18, 24; 3,000 operands each): the best pair leaves rows 0.026 to 0.039 ulp apart. A further error source acts there. Rows whose RD and RU agree (110 of 48,000 for j = 16 to 19) pin the value exactly: they are not on one line `S + P * (e^t - 1)` per interval (about 0.04 ulp off whatever the cut of x * C before the reduction, 67 to 74 bits or none), and no P on the 64-bit grid near 2^(j/64) with the product rounded at 64 or 67 bits makes S constant (spread 0.03 to 0.05 ulp). The table's values and most of the jitter are found since (`VALUE-table-centred`, next line): the jitter is the reduced argument rounded to 64 bits before the product, and the table is centred at (2j + 1)/128 | measured | 1,024 walks of 256 across [1/4, 1/2) and 256 across (-1/2, -1/4] (`intervals`) |
| `X87.F2XM1.INTEL-6-60.VALUE-table-centred` | From 1/4 to 1/2 in magnitude, with `j = floor(64 abs(x))`, `c = (2j + 1)/128`, `x = s (c + r)` (so `abs(r) <= 1/128`) and `t = s r C`, the internal value is `T + P * (t64 + Q)`: `T = 2^(s c) - 1` rounded to nearest at 67 bits, `P = 2^(s c)` rounded to nearest at 64 bits, `t64 = t` rounded to 64 bits (nearest; ties to even and away score alike), `Q = e^t - 1 - t`. 99,044 of 100,000 random operands of the binade (50,000 per sign) under RN, RD and RU together, against 93,345 for the exact rounding; T at 66 or 68 bits gives 86,484 and 92,865, T cut at 67 bits 86,429. How it was found: on rows whose RD and RU agree (2,823 of 4,000,000 random operands; 6,903 of 3,000,000 for j = 16 alone) the residual against the exact value is smallest at the middle of each 1/64 interval and grows toward both ends, its spread doubling exactly where `abs(t)` crosses 2^-9 and 2^-8 (sd 0.24, 0.49, 0.96 units of 2^-72 per binade of t): the reduction is centred and the noise is relative to t. Regressed on candidate rounding errors, `P (t64 - t)` takes coefficient 0.983 (R^2 0.358, j = 16); the fitted T is the exact one plus 2.87 units of 2^-72, where T rounded to 65 to 67 bits is +3.06. What is left after `P (t64 - t)` is still relative to t, with no sawtooth in the fractions of t (63 to 66 bits), E (62 to 65), `P * t64` (63 to 65, own binade or the exponent sum) or E rounded at 63 or 64 bits: one more source of about the size of a 64-bit rounding of t is open. The model loses 173 deep-walk rows the exact rounding had (`f2xm1-table-lost.tsv`) and gains 1,963; on the map it loses 162, 194, 197 rows of `map-exp` under RN, RD, RU and 147, 162, 175 of `map-pow2` (`f2xm1-table-map-lost.tsv`, all in [1/4, 1/2)) and gains 2,191, 2,227, 2,224 and 2,076, 2,130, 2,117 | measured | `intervals` on random operands of the binade (lane x87b, scripts in its run folder); deep walks |
| `X87.F2XM1.INTEL-6-60.VALUE-table-half-up` | From 1/2 to 1 in magnitude the same table form (j to 63) does not hold: 46,468 of 50,000 random operands with T at 68 bits, 45,500 at 67, against 46,717 for the exact rounding. Excel's chains never reach this binade (EXP's fraction is below 1/2 in magnitude) (with the 1/64 spacing; a 1/32 table holds: `VALUE-table-half`) | measured | `intervals`, 50,000 random operands |
| `X87.F2XM1.INTEL-6-60.VALUE-table-half` | From 1/2 to 1 in magnitude the table form of `VALUE-table-centred` holds with a 1/32 table: `j = floor(32 abs(x))`, `c = (2j + 1)/64`, `x = s (c + r)` (`abs(r) <= 1/64`), `t = s r C`, the internal value `T + P * (t64 + Q)` with T rounded to nearest at 67 bits, P at 64 and t64 = t rounded to 64 bits. Found from the exact rounding's misses: across 1/64 bins of `abs(x)` (100,000 random operands, both signs) the miss rate jumps between neighbouring 1/32 intervals (0.013 to 0.148) and is equal within each pair of 1/64 bins, so the table steps at 1/32 (x87c's 1/64 table does not hold here). RN, RD and RU together (lane scripts): 30,000 operands: exact rounding 28,045, 1/32 table 29,686 (T at 68 bits 27,750; the 1/64 table at best 27,932; t unrounded 29,650; P at 67 bits 29,681). Holdout (seed 0x87e1a001, drawn after the form was fixed): 100,000 operands of [1/2, 1) 93,453 -> 98,966. Soft-Intel equal to the hardware, canary F2XM1 `random` 133f; 173f; 1b3f; 1f3f; 123f; 103f 4,094; 4,093; 4,093; 4,094; 4,094; 4,094 -> 4,096; 4,095; 4,095; 4,096; 4,096; 4,096 of 4,096, `walk` 133f; 173f; 1b3f 4,032; 4,035; 4,034 -> 4,086; 4,086; 4,085 (loses 5 walk rows near 0.7: `f2xm1-table-half-lost.tsv`); `special` unchanged; deep walks and `map-exp`, `map-pow2` unchanged (they stay below 1/2). The remaining 1% is the table path's open error (as from 1/4 to 1/2). Excel's chains never pass F2XM1 an operand from 1/2 up | measured | `intervals`, canary (lane x87e: f2_scan.py, f2_half.py in its run folder) |
| `X87.F2XM1.INTEL-6-60.VALUE-table-operand` | In both tables (from 1/4 to 1) the body `t64 + Q` enters the product with P as a multiplier operand, rounded to nearest at 64 bits, and the product is cut toward zero to 67 bits before T is added exactly: `T + cut67(P * RN64(t64 + Q))`, rounded once. This is the further source of about the size of a 64-bit rounding of t that `VALUE-table-centred` left open. RN, RD and RU together (lane scripts), 50,000 operands each: [1/4, 1/2) 49,527 -> 49,646, [1/2, 1) 49,460 -> 49,618; the body rounded alone 49,561 and 49,527, the product cut alone 49,521 and 49,474; the body cut instead of rounded 49,309 and 49,274; the product rounded at 67 or cut at 68 bits, or floored or ceiled, or the final sum cut at 67 to 72 bits, all lower; Q as the small path's Q64 the same; T at 66 or 68 bits or P at 67 bits lower. Holdouts (seeds 0x87e1b001 for [1/4, 1/2), 0x87e1b002 for [1/2, 1), drawn after the form was fixed), 100,000 operands each: 99,106 -> 99,347 (gains 433, loses 192) and 98,932 -> 99,153 (gains 467, loses 246). Soft-Intel equal to the hardware: deep walks 1,047,838 -> 1,047,882 of 1,048,576 (gains 97, loses 53); `map-exp` RN; RD; RU 4,193,543; 4,193,498; 4,193,526 -> 4,193,601; 4,193,601; 4,193,621, `map-pow2` 4,193,539; 4,193,566; 4,193,533 -> 4,193,632; 4,193,633; 4,193,614 of 4,194,304 (478 map rows lost over the six); canary `walk` 133f; 173f; 1b3f 4,086; 4,086; 4,085 -> 4,089; 4,090; 4,091, `random` and `special` unchanged (2 canary rows lost). Lost rows: `f2xm1-table-operand-lost.tsv`. What is left (about 0.65% of the binade) lies within about 5/128 of a unit, mostly with the model above the hardware, and is densest in two entries (the 1/32 table's last interval, both signs, and j = 30 of the 1/64 table above zero, 2.3 to 2.5% each) | measured | `intervals`, deep, map, canary (lane x87e: f2_body.py, f2_hold.py, f2_entry.py in its run folder) |
| `X87.F2XM1.INTEL-6-60.VALUE-table-p` | In both tables P is `1 + T` (T the 67-bit table value) rounded to nearest at 64 bits, ties to even, not `2^(s c)` rounded: the two differ on three of the 64 entries (j = 31 of the 1/32 table, both signs, and j = 30 of the 1/64 table above zero), which were the three entries with the most misses (2.3 to 2.5%, both directions); on each, P one unit off in exactly the direction `RN64(1 + T)` gives scores 99 to 134 rows better of about 6,100, and on control entries worse; the one entry where `1 + T` lies on a 64-bit midpoint (j = 27 of the 1/32 table above zero) follows ties to even. RN, RD and RU together (lane scripts): x87e's four 100,000-operand sets 99,335 -> 99,393, 99,243 -> 99,366, 99,347 -> 99,423, 99,153 -> 99,240. Holdout (seed 0x87e1e001, drawn after the form was fixed): 300,000 operands of [1/4, 1) 297,708 -> 297,983 (gains 319, loses 44). Soft-Intel equal to the hardware: deep walks 1,047,949 -> 1,048,009 of 1,048,576 (gains 65, loses 5); `map-exp` RN; RD; RU 4,193,662; 4,193,699; 4,193,647 -> 4,193,690; 4,193,723; 4,193,667, `map-pow2` 4,193,706; 4,193,706; 4,193,658 -> 4,193,717; 4,193,718; 4,193,670 of 4,194,304 (43 map rows lost); canary unchanged. Lost rows: `f2xm1-table-p-lost.tsv` | measured | `intervals`, deep, map, canary (lane x87e: f2_entry.py, f2_entry2.py, f2_pt.py in its run folder) |
| `X87.F2XM1.INTEL-6-60.VALUE-model` | The model with the 64-bit higher-order part and the centred table: deep walks 1,047,838 of 1,048,576 (exact rounding 945,947; the cut form alone 1,042,174; with the higher-order part but the exact rounding from 1/4 up 1,046,048); in [1/4, 1/2) 65,267 of 65,536 (63,477); canary `random` 4,094 of 4,096 under 133f (3,674; 4,092 before the table), `walk` 4,032 (3,752; 4,008), `special` 18 of 33 modelled (18); test `f2xm1_models_against_this_processor` 19,997 of 20,000 to nearest, 19,993 toward zero (19,987 and 19,981 before the table) | measured | deep.tsv; canary rows from `canary --only F2XM1` (the committed canary.tsv's model columns predate the table) |
| `X87.F2XM1.INTEL-6-60.VALUE-map` | As calc-func calls it, 4,194,304 rows each (map.tsv): `map-exp` (EXP's fraction, [0, 1/2)) 4,193,543; 4,193,498; 4,193,526 under RN; RD; RU (exact rounding 3,771,584; 3,774,114; 3,765,393; the cut form alone 4,187,450 under RN; before the table 4,191,514; 4,191,465; 4,191,499); `map-pow2` ((-1/2, 1/2)) 4,193,539; 4,193,566; 4,193,533 (exact rounding 3,771,420; 3,770,851; 3,771,160; before the table 4,191,610; 4,191,598; 4,191,591). The model's misses lie from 2^-10 to 1/2 (`VALUE-r-near-ties`, and the table's remaining noise from 1/4 up) | measured | map.tsv; the missed rows by `map --listed` |


## The AMD model of F2XM1 (dc-gj1cr.4)

On dna-firehorse (AMD-23-1, stepping 2, CPUID `00800f12`, microcode `0x1000065`),
the 68-bit rational model in `soft87::amd::ext_f2xm1` evaluates `u = x P(x²)` and
`v = Q(x²)` with nearest-even Horner steps, then rounds `2u/(v-u)` under the
instruction's rounding control. It was fitted from normal instruction probes in
`d75d0dc52`. In canary/4's random set under RN it matches 4,090 of 4,096, compared
with 3,695 for the current Intel model. Across 48 positive boundaries `j/64`,
`16 <= j < 64`, each side sampled at 1,024 offsets, the largest difference between
mean error-interval midpoints was 0.01862 extended ulp (2.70 standard errors).
The edge sweep supplies no evidence of the repeated jumps seen on Intel.

| Set | Rows | Exact rounding RN/RD/RU | Rational model RN/RD/RU |
|---|---:|---:|---:|
| Deep walks | 1,048,576 | 1,017,394 (RN) | 1,047,069 (RN) |
| Map EXP | 4,194,304 | 4,085,006 / 4,084,335 / 4,084,335 | 4,192,695 / 4,192,686 / 4,192,686 |
| Map signed pow2 | 4,194,304 | 4,085,079 / 4,084,818 / 4,084,818 | 4,192,876 / 4,192,813 / 4,192,813 |
| Canary random | 4,096 | 3,987 (RN) | 4,090 (RN) |
| Canary walk | 4,096 | 3,972 (RN) | 4,030 (RN) |
| Holdout EXP | 1,048,576 | 1,021,199 / 1,021,027 / 1,021,027 | 1,048,210 / 1,048,176 / 1,048,176 |
| Holdout signed pow2 | 1,048,576 | 1,021,261 / 1,021,299 / 1,021,299 | 1,048,207 / 1,048,198 / 1,048,198 |

The holdout seed `579549655` was drawn after the rational model was frozen. The
rows exact rounding matched and the rational model missed are listed in the
`f2xm1-*-lost.tsv` files under `hosts/dna-firehorse` (791 deep, 4,920 map, and
96 canary observations). Normal-operand differences remain with dc-gj1cr.4.
The full extended exception and encoding cases are owned by dc-r8tc9.

A refit that let the cubic coefficient of `Q` vary reduced disagreements from
1,129 to 727 among 129,024 RN/RD/RU observations of independent signed operands
with `1/128 <= |x| < 1`. It improved the RN canary walk to 4,066, while the deep
walks dropped to 1,046,887 and the EXP map RN dropped to 4,192,440. The inherited
fit was retained at that stage. Fusing Horner steps at the inherited coefficients improved
at most 4 of 196,608 observations. Narrowing the final numerator or denominator
to 66 or 67 bits increased the disagreements on that sample.

The next refit kept the 68-bit Horner evaluation and exact quotient. It
estimated the coefficients from 524,288 window probes and 26,624 near-tie inputs, then constrained
the fit with hardware results at 1, several inputs immediately below 1 in
magnitude on both signs, and four inputs from Excel EXP. All four Excel answers match the
EPYC result on build 16.0.20625.20142. Soft-AMD EXP improves from two matches to
four. The input encodings are `bfd0b9f00a4199ea`, `bfc552a489c5e2df`,
`bfd0aa03a85726fc` and `bfcbd6dbaf60d52a`.

| Set | Rows | Inherited model RN/RD/RU | Refit RN/RD/RU |
|---|---:|---:|---:|
| Deep walks | 1,048,576 | 1,047,069 (RN) | 1,048,174 (RN) |
| Map EXP | 4,194,304 | 4,192,695 / 4,192,686 / 4,192,686 | 4,193,866 / 4,193,835 / 4,193,835 |
| Map signed pow2 | 4,194,304 | 4,192,876 / 4,192,813 / 4,192,813 | 4,193,916 / 4,193,863 / 4,193,863 |
| Canary random | 4,096 | 4,090 (RN) | 4,093 (RN) |
| Canary walk | 4,096 | 4,030 (RN) | 4,063 (RN) |

A new holdout seed, `3321096149`, was drawn after the final fit. The EXP map
matches 1,048,470 / 1,048,449 / 1,048,449 and signed pow2
1,048,483 / 1,048,467 / 1,048,467 (RN/RD/RU, 1,048,576 per mode).
The refit changes 21 deep, 231 map and 42 canary matches to results one
extended ulp from the hardware. The coefficient changes move those operands
across rounding boundaries. The rows are in `hosts/dna-firehorse/f2xm1-active-*-lost.tsv`.
The remaining normal-operand differences belong to dc-gj1cr.4. The remaining
extended exception and encoding cases belong to dc-r8tc9.

A further fit used paired positive and negative probes of the same magnitude.
An allowed pair of polynomial outputs had to satisfy all six RN, RD and RU
measurements. Of 196,608 magnitudes, the previous model missed at least one
rounding on 2,210. Changes of at most two 68-bit units in each polynomial
output admit all six hardware results on each of those 2,210 pairs. The
refit used those constraints with an independent sample near rounding boundaries.

The refit raises deep walk RN from 1,048,174 to 1,048,555 of 1,048,576.
Canary RN rises from 4,093 to 4,096 in random and from 4,063 to 4,096 in walk,
of 4,096 each. Fresh seed `3877645339` gives EXP
1,048,567 / 1,048,571 / 1,048,571 and signed pow2
1,048,573 / 1,048,569 / 1,048,569 (RN/RD/RU of 1,048,576).
Touchstone re-read the four EXP witnesses and eight ordinary EXP answers
on build 16.0.20625.20142. All 12 stayed unchanged and the four Soft-AMD
witnesses still match.

The refit loses one deep row and seven holdout observations by one extended
ulp. Changes in the coefficients shift those rounding decisions. The rows
are in `hosts/dna-firehorse/f2xm1-projection2-*-lost.tsv` and belong to
dc-gj1cr.4.

The full maps at the original seed confirm the improvement. Each shape contains
4,194,304 operands. EXP moves from 4,193,866 / 4,193,835 / 4,193,835 to
4,194,270 / 4,194,277 / 4,194,277 and signed pow2 from
4,193,916 / 4,193,863 / 4,193,863 to 4,194,280 / 4,194,275 / 4,194,275
(RN/RD/RU). The native atlas and the independent integer evaluation give
the same counts. Thirty-five full-map observations moved from a correct
result to a result one extended ulp away. The lost rows are in
`hosts/dna-firehorse/f2xm1-projection2-map-lost.tsv` and remain with dc-gj1cr.4.

In 711 windows of 385 adjacent magnitudes, both signs were read under RN, RD
and RU. A common adjustment to each polynomial's unrounded output within a
window explains all pairs in 597 windows with 68-bit polynomial outputs and
10 with 67-bit outputs. The comparison of inner steps is in
`hosts/dna-firehorse/f2xm1-window-precision.tsv`. Fitting the numerator and
denominator from the window bounds improves the existing 68-bit model.

| Set | Rows per mode | Earlier paired fit RN/RD/RU | Window fit RN/RD/RU |
|---|---:|---:|---:|
| Deep walks | 1,048,576 | 1,048,555 (RN) | 1,048,573 (RN) |
| Map EXP | 4,194,304 | 4,194,270 / 4,194,277 / 4,194,277 | 4,194,300 / 4,194,302 / 4,194,302 |
| Map signed power of two | 4,194,304 | 4,194,280 / 4,194,275 / 4,194,275 | 4,194,303 / 4,194,301 / 4,194,301 |

Post-freeze seed `1053427430` gives 1,048,576 in all three EXP modes and
1,048,574 / 1,048,576 / 1,048,576 for signed powers of two. The previous
fit misses 35 observations on this seed and the window fit misses two.
Every random and walk canary match is retained. The full maps, deep walks,
canaries and holdout have no lost matches. The remaining normal differences
are listed in `hosts/dna-firehorse/f2xm1-window-remaining.tsv` and belong to
dc-gj1cr.4. Extended exceptions and encodings remain with dc-r8tc9.

Searching nearby representable coefficients with the same 68-bit arithmetic
matches all 1,048,576 deep RN observations. The full EXP map matches all
4,194,304 operands per mode. The signed-power map matches 4,194,303 in each
mode. On post-freeze seed `564977177`, all six map runs match all 1,048,576
operands. Canary counts are unchanged.

An additional stratified sample with 524,288 magnitudes at each exponent
from −12 to −1 tests both signs under RN, RD and RU. On seed `564977189` the
number of differences falls from 783 to 371 of 37,748,736 observations. The
change repairs 760 differences and moves 348 rows by one extended ulp away
from hardware. One full-map row also moves by one extended ulp. These
rounding-boundary rows are listed in
`hosts/dna-firehorse/f2xm1-lattice-random-lost.tsv` and
`hosts/dna-firehorse/f2xm1-lattice-map-remaining.tsv`. The remaining normal
differences, most at magnitudes from 0.5 to 1, stay with dc-gj1cr.4.

Threshold probes of the 68-bit Horner sums constrain the linear coefficient
of each polynomial to its existing value. Each intersection used 176
thresholds. Holding those coefficients fixed and searching the four higher
coefficients resolves all 248 disagreeing pairs in the fit and all four
disagreeing pairs in a separate sample used to choose the fit.

On seed `3819204520`, drawn after freezing the coefficients, 37,748,736
stratified RN/RD/RU observations have 10 mismatches, down from 632. The ten
lost results are one extended ulp from hardware at magnitudes above 0.5.
They are listed in `hosts/dna-firehorse/f2xm1-first-terms-lost.tsv` and stay
with dc-gj1cr.4. The deep walks retain all 1,048,576 RN matches and canary
counts are unchanged. Held-out seed `3154864581` matches all 6,291,456
EXP and signed-power map results, up from 6,291,454. Touchstone returned
the same 12 EXP answers before and after the refit.

Fixing the denominator's cubic coefficient at exactly 1 and refining the
two higher numerator coefficients resolves the remaining observed AMD normal
differences. After the freeze, seed `2476953405` matches all 75,497,472
stratified observations under RN, RD and RU, with 15 gains and zero losses.
The 262,144 adjacent magnitudes immediately below 1 match on both signs
under all three modes, 1,572,864 results with 26 gains and zero losses.
Thirty additional binades from -16,381 to -13 match all 1,474,560 results.
Map seed `3458691168` retains all 6,291,456 matches. All 12 live EXP answers
were stable again. The open Intel paths remain with dc-gj1cr.4, and extended
exceptions and encodings remain with dc-r8tc9.

### AMD F2XM1 inner sums (2026-12-28)

On dna-firehorse (AMD-23-1, stepping 2, CPUID `00800f12`), the first
version of the [focused search](HARNESS.md#directed-search) found 8
differences among 4,174 operands (seed 28112). Each operand exposed
a decrease by one step in P[3], the coefficient of x⁷ in x P(x²).

For example, at `3ffeeb5b29ab85fb666e` the fractional parts of the
three sums in P, innermost first, were 2049/4096, 129/256 and 33/64
in units of the respective 68-bit grids. One step down in P[3] turns
all three into ties with even lower neighbours. The result under RD
changes from `3ffee42aa70f0e2e0cef` to the processor's
`3ffee42aa70f0e2e0cee`. RN alone misses this difference.

With the other coefficients fixed, the matching probes suggested
searching down to −352 steps. For each bisection choose an operand
separating the two adjacent values at the split. Nine questions
(28113) led to −38. Replaying all integer offsets from −352 through
0 on the eight differences and these nine probes left only −38.
The significand at exponent −7 changes from `0xca971a0ec1c941429`
to `0xca971a0ec1c941403`. The unit is 2⁻⁷⁴.

After freezing that choice, six fresh questions on each side (28114)
gave 6 differences in 12 operands before and 0 after. Across discovery,
bisection and this check, 19 operands differed in 37 operand and mode
pairs. The test `amd_f2xm1_inner_sums` keeps them and the matching
lower witness. Two further **positive** operands give the bounds
without having to assume monotonicity on negative x (28121).

| P[3] change from the new value | x | RD on AMD and in the model | RD with the change |
|---|---|---|---|
| −1 | `3ffee960cc8da7017f18` | `3ffee1949e46d1a72adc` | `3ffee1949e46d1a72adb` |
| +1 | `3ffef40cdfa5faf34b3b` | `3ffeefb305e150666e44` | `3ffeefb305e150666e45` |

## The AMD model of FPATAN (dc-gj1cr.6)

On AMD-23-1, the smaller magnitude divided by the larger is rounded to nearest at
68 bits. For tiny ratios, the arctangent is just below that quotient. Quadrant
placement combines the core angle with pi or pi/2 where required, with pi
rounded to 68 bits. The exact arctangent of the 68-bit quotient approximates
the hardware's core angle. A sweep at all 63 positive boundaries `j/64` found
no repeated jumps like those on Intel. The largest difference between the mean
error-interval midpoints on opposite sides was 0.02342 extended ulp.

On held-out seed `1822251406` (drawn after the implementation was frozen),
the 68-bit quotient and quadrant model reduces 66,246 to 3,814 mismatches
across 3,735,552 observations of paired finite operands under RN, RD and RU.
The positive-divisor case with the smaller numerator improves from 24,904 to
1,245 mismatches. The 1,664
lost observations are in `hosts/dna-firehorse/fpatan-quotient-pairs-lost.tsv`.
On canary/4 under RN, the random set improves from 4,022 to 4,093 and reduced
ATAN from 4,003 to 4,094, of 4,096 each. The 28 canary losses are in
`hosts/dna-firehorse/fpatan-quotient-canary-lost.tsv`.

Touchstone Excel 16.0.20625.20142 matches the native instruction chain on all
15 discriminating worksheet ATAN inputs. The software baseline and new model
each match two. The quotient adjustment shifts the binary64 store across its
rounding boundary on two gains and two losses. The lost inputs and exact
answers are in `hosts/dna-firehorse/fpatan-quotient-worksheet-lost.tsv`.
The reduced-angle approximation, the normal-operand losses and the ATAN
differences belong to dc-gj1cr.6. Extended exceptions belong to dc-r8tc9.

The measured core-angle error for ratios in [2^-10, 1/2) has a smooth
component. A degree-10 Chebyshev fit in `8q^2 - 1`, scaled by `q^3 * 2^-64`,
approximates that component across the interval. With the fit frozen, paired
normal operands on seed `3963170431` improve from 3,603 to 3,130 mismatches
in 3,735,552 observations. For a positive divisor and a smaller numerator,
mismatches fall from 1,166 to 706. Map seed `1051302306` improves from
9,433,709 to 9,435,231 matches in 9,437,184 observations. The fit shifts
results across an extended rounding boundary on 80 raw and 114 map losses.
Both sets of losses are in `hosts/dna-firehorse/fpatan-angle-lost.tsv`.

All 24 worksheet observations agree with the native chain and were stable
across two Touchstone batches on Excel 16.0.20625.20142. The software model
improves from 3 to 17 matches, including 1 to 7 of the nine disagreements
found on fresh seed `2837923213`. The fit moves the result for
`3fdad83f26dbb4cb` across the binary64 rounding boundary, from Excel's
`3fd96b0e858427a1` to `3fd96b0e858427a2`. This row and the remaining
normal-angle discrepancies belong to dc-gj1cr.6.

For ratios from 1/2 to 1 a degree-six fit in `4q - 3` uses intervals
bounded by the three hardware rounding modes. The polynomial approximates
the scaled core-angle residual in that range. On frozen seed `4109052397`
the model reduces raw mismatches from 12,591 to 12,400 of 14,942,208.
Map seed `1264278065` improves from 9,435,203 to 9,435,271 matches of
9,437,184. The 699 raw and 182 map losses crossed rounding boundaries
and are listed in `hosts/dna-firehorse/fpatan-upper-lost.tsv`.

Live Excel matches native AMD on all 37 worksheet inputs. Software improves
from 18 to 24 matches, including 1 to 4 on 13 fresh discriminants. The one
worksheet loss is input `3ff647d3aec59b43`, which changes from the Excel
answer `3fee56262953bb30` to `3fee56262953bb31`. The angle calculation
and the worksheet residuals remain in dc-gj1cr.6. Extended exceptions belong
to dc-r8tc9.

### The AMD core angle and quadrant rounding (ast1, 2026-12-15)

For finite nonzero inputs on dna-firehorse (AMD-23-1, stepping 2, KVM,
revision `0x1000065`), one ratio replaces the two fits. Let RN round
to nearest-even at 68 significant bits. With q the RN quotient of
the smaller magnitude by the larger, compute

- `z = RN(q q)` and `c = RN(q z)`
- `N = RN(c P(z))` and `d = RN(N / Q(z))`, with a separate RN after
  each Horner product and sum in the degree-seven polynomials.

For x positive and |y| ≤ |x|, the final operation is q − d. Keep exact
ties. Otherwise form `a = RN(q − d)` before the final operation. Use
π − a for x negative and |y| ≤ |x|, π/2 + a for x negative and |y| > |x|,
or π/2 − a for x positive and |y| > |x|, with π rounded to 68 bits.
Apply the sign of y and round under the requested control.

For positive y ≤ x, equal downward and upward results fix d exactly
under this subtraction model. We found 23,019 such pairs in 6,291,456.
For example, y = binary64 `3fcc72dccfee1215` and x = 1 give extended
`3ffcdff30598f2dfbef7` in both modes. The two adjacent 68-bit factors
bracketing d/q give products 0.946 and 0.832 units of d's last place
either side of d. Neither rounds to d. This excludes multiplying a
68-bit ratio by q as the last step in d.

We approximated `1 − atan(√z)/√z` by `z P(z)/Q(z)` on [0,1] with a
zero at the origin, minimizing relative angle error by Remez iteration.
The oscillations in the observed errors suggested numerator and
denominator degrees summing to 15. To distinguish candidates we used
small q near roots where q − atan(q) is an integer number j of extended
angle steps. In the binade starting at 2⁻²³, 2,228,224 probes gave 3,104
exact ties. Since d there is j times a power of two, the requirement
that a 68-bit numerator divided by Q round to d constrains Q's low
bits. For a monic denominator of degree seven, the constraints gave
55,453 modulo 131,072 for the constant's significand. The refined
degree 8/7 approximation gives `bca4edb905862d89d`, with those low bits.

Q's coefficients round directly to 68 bits. For P, from constant up,
the changes from nearest rounding are +1, +1, 0, 0, −2, −1, 0, 0 units
of the respective last places. All 23,019 tied pairs then agree. For
each of the 16 coefficients, moving to either adjacent representable
value loses a hardware result. Two examples for the highest term
of P, with x = 1 and extended operands, are below.

| Change | y | Control | Hardware and model | Changed model |
|---|---|---|---|---|
| P₇ next lower | `3ffeff291bc651d4395d` | `133f` | `3ffec8a43b60151b4b17` | `3ffec8a43b60151b4b18` |
| P₇ next higher | `3ffeffe42cef68649493` | `173f` | `3ffec901f05841b6d1f1` | `3ffec901f05841b6d1f0` |

The arithmetic model matched 75,497,472 independent hardware results
under RN, RD and RU (seed `1083613429`). The CalcFunc implementation
matched another 14,155,776 on signed operands including tiny ratios.
In the paired subset of 442,368 the previous implementation missed
2,581. With the usual canary inputs and hardware digests the random,
walk and two ATAN chains went from 47 differences to zero in 61,440.
The special set went from 5,556 to 5,534 differences in 13,254
(dc-r8tc9). The lists show no canary losses. The 1,048,576 deep
observations went from 739 misses to zero. With AMD scoring the 576 map
chunks kept the same input and hardware digests. The three rounding
modes RN, RD and RU went from 2,663, 2,546 and 2,501 differences
respectively to zero in 12,582,912 comparisons per mode.

In Excel for Windows 16.0.20625.20206 on Ryzen 7 4800H the revised
software and native AMD each matched all 103 rechecked ATAN inputs.
Software had missed 13 full-bank readings including `3ff647d3aec59b43`
and 63 new worksheet cases. All 181,450 ATAN rows in the full bank
at `2005ad7ec8` now agree with Soft-AMD. Probes, coefficients, searches
and worksheet replies are in `dna-firehorse:~/codex-runs/ast1/run51/`.

## The Intel model of FPATAN (dc-gj1cr.6)

`Soft-Intel` and `Hybrid-Intel` answer FPATAN(y, x) of finite nonzero operands from the angle of
the smaller of `abs(y)`, `abs(x)` over the larger. Through 3/64 they use a degree-13 polynomial
of that quotient cut to 67 bits. Below 2^-40 they use the cut quotient itself. Above 3/64 they
use a table of atan(j/32) and a degree-9 polynomial of the remainder, cut to 67 bits. For x > 0 and
`abs(y) <= x` the angle is the result; otherwise the angle is cut to 67 bits and taken from pi/2
(`abs(y) > x > 0`), from pi (x < 0, `abs(y) <= abs(x)`) or added to pi/2 (x < 0,
`abs(y) > abs(x)`), pi and pi/2 rounded to nearest at 67 bits (calc-func
`soft87::fpatan_table32`, `fpatan_angle_intel`). Zeros and infinities use the shared
reference. See [special operands](#intel-special-operands-2026-12-27) for NaNs.

### Rounding inside the arctangent polynomials (2026-12-27)

For `t` the cut quotient or the cut table remainder, form
`z = RN64(t trunc64(t))` and `v = RN64(z z)`. The first truncation matters for
non-unit divisors. Form the correction as `cut67(cut67(t z) G)`. In each path
G interleaves two polynomials in v. Their last sums are cut to 67 bits,
the products are cut to 67 bits and the combined sum is rounded to 64.
The direct path has one further term in each half, with the inner sum
rounded to 64. Subtract the correction before rounding the direct result
or cutting the residual for addition to the table angle.

The coefficients minimise the error of atan(t)/t up to 0.047 and 0.016
respectively. Round the first free coefficient to 67 bits, fix it, solve
again for the others and round them to 67 bits. On INTEL-6-60, 0 of 215,688
probes selected near rounding boundaries differed with these steps. The
following separate samples use SplitMix64 and the same operand construction
as the 2026-12-27 captures. For the first three sets y is q times x, q is
uniform over the stated range and a varying x has a random significand
in [1, 2). A row differs if any of RN, RD or RU differs.

| Seed | Inputs | Rows | Before RN, RD, RU | Before any | After any |
|---|---|---:|---|---:|---:|
| `0x6a271` | [1/64, 3/64), x = 1 | 2,097,152 | 87, 89, 98 | 226 | 0 |
| `0x6a272` | [1/64, 3/64), varying x | 2,097,152 | 389, 411, 429 | 879 | 0 |
| `0x6a273` | [3/64, 1), varying x | 2,097,152 | 1, 0, 2 | 3 | 0 |
| `0x6a274` | capture distribution, all quadrants | 2,097,152 | 23, 24, 25 | 53 | 0 |

### Arctangent boundaries on INTEL-6-60 (2026-12-27)

At a tie between two table centres use the lower centre. At 19/64,
both atan(19/64) and the angle for the reciprocal distinguish the
two choices. For a tiny ratio, adding the angle to pi/2 or subtracting
it from pi or pi/2 can lose bits below the 128-bit sum. Retain the
sticky bit and account for a borrow before rounding. Both cases
appeared in walks around multiples of 1/128 and powers of two.

Fresh SplitMix64 inputs after fixing both rules. Denominators vary in
significand and exponent. The three sets include exchanged operands and
both signs of x. Count one difference if RN, RD or RU differs.

| Seed | Smaller magnitude divided by larger | Rows | Before | After |
|---|---|---:|---:|---:|
| `0x6a281` | Odd multiples of 1/64 from 3/64 to 63/64, larger significand divisible by 64 | 524,288 | 17,921 | 0 |
| `0x6a282` | Same grid with arbitrary divisors, numerator within two steps of the rounded product | 524,288 | 168 | 0 |
| `0x6a283` | Odd multiples of 2^-65 through 9 times 2^-65, numerator within four steps | 524,288 | 14,840 | 0 |

### Earlier measurements

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.FPATAN.INTEL-6-60.VALUE-table-32` | From 3/64 to 1 in `q = abs(y)/x` the error against the exact value is one offset per interval between odd multiples of 1/64 (jumps at 5/64, 7/64, 11/64, 13/64, 15/64, 19/64 ... 31/64, about -0.05 to +0.05 ulp), so the table points are j/32. With `j` the nearest integer to 32 q, `c = j/32`, `T = atan(c)` rounded to nearest at 67 bits and `r = (abs(y) - c x) / (x + c abs(y))` cut toward zero to 67 bits, the result is `sign(y) (T + atan(r))` rounded once: as ATAN calls it (x = 1), 19,855 of 20,000 random operands of [1/16, 1) under RN, RD and RU together (exact rounding 18,686); T unrounded 18,686, r rounded to 64 bits 19,571. For other divisors the reduction is formed from y and x, not from a rounded quotient: 38,349 of 38,683 random pairs with x from 2^-20 to 2^20 (exact rounding 36,030; r from the quotient rounded to 64 bits 21,642, to 67 bits 36,441). Below 3/64 there is no table: from 1/64 to 3/64 (j = 1) the exact rounding gives 59,824 of 59,840 and the table form 55,149; below 1/64 39,997 of 40,000 | measured | `intervals` on random operands (lane x87b, scripts in its run folder) |
| `X87.FPATAN.INTEL-6-60.VALUE-table-noise` | (Explained by `VALUE-table-polynomial` below.) What the table form leaves grows as q falls: per binade of q from 1/16 up, 1.7%, 0.7%, 0.4%, 0.1% of rows missed (x = 1, positive y), the needed corrections about 2^-73.5 in absolute size in every binade (up to 0.03 ulp at 1/16, 0.002 at 1/2); from 3/64 to 1/16, 3.7%. Not it: the denominator rounded or cut at 64 or 67 bits, the quotient cut or rounded at 64 to 68 bits, `r` as the numerator times a reciprocal rounded at 64 to 70 bits, `atan(r)` as `r + RN64(r64 * R)`, `r`, `atan(r)` or T on absolute grids of 2^-70 to 2^-76 | measured | same |
| `X87.FPATAN.INTEL-6-60.VALUE-model` | The model with the table: deep walks 1,047,479 of 1,048,576 (exact rounding 1,038,919; gains 9,071 and loses 511 rows, listed per walk in `fpatan-table-deep-lost.tsv`); 400,000 random operands of [1/16, 1) as ATAN calls it 398,898 under RN (386,858); 120,000 of [2^-7, 2^-4) 119,725 (119,201); 40,000 pairs with other divisors 39,805 (38,649); canary `random` 3,998 of 4,096 under 133f (3,993), `walk` 4,094 (4,015), `chain-atan` 4,093 (4,091), `chain-atan-reduced` 3,822 (3,819), `special` 1,265 (1,260). Canary rows lost: 3 of `chain-atan-reduced` 133f, 1 each under 173f and 1b3f, 2 of `chain-atan` 133f and 2 under 1b3f, 1 of `random` under 1b3f and 1f3f, 3 of `walk` under 173f and 3 under 1b3f | measured | deep, canary, `intervals` (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-holdout` | Seed 0x62b8bfac (the id of 62b8bface, which froze the table), drawn after the freeze: ATAN's shape, 250,000 random x from 2^-5 to 1, both signs, 249,165 under RN (exact rounding 242,434); 50,000 pairs with other positive divisors 49,747 | measured | `intervals` (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-above` | With x > 0 and `abs(y) > x` the error, binned by `q = x/abs(y)`, jumps at the same odd multiples of 1/64 as below 1: the angle of q is formed as for `abs(y) <= x` (the table from 3/64, the exact angle below), cut toward zero to 67 bits, and subtracted from pi/2 rounded to nearest at 67 bits (66, 67 and 68 bits give one value); the difference is rounded once. As ATAN calls it (x = 1, y from 1 to 16) 5,990 of 6,000 under RN, RD and RU together (exact rounding 5,522); the sum cut at 68 bits instead, 5,768; a combined table `pi/2 - atan(c)` rounded at 67 bits less atan(r) falls below the exact rounding in every binade of y from 1 to 16 (16,997 against 17,161 of 20,000 in [1, 2)). Pairs with other divisors (|y| up to 2^7 x): table ratios 18,477 of 18,501, direct ratios (q below 3/64) 11,467 of 11,499 (exact rounding 17,198 and 11,127) | measured | `intervals` (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-model-above` | With `abs(y) > x` modelled: 120,000 random y in [1, 64) with x = 1, 119,927 under RN (117,553 before); 30,000 general pairs with `abs(y) > x`, 29,977 (29,385); canary `random` 4,014 of 4,096 under 133f (3,998), 4,004, 3,991, 4,013 under 173f, 1b3f, 1f3f; `special` 1,269 of 2,209 (1,265); no canary row lost; deep walks unchanged (they stay below 1) | measured | `intervals`, canary (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-holdout-above` | Seed 0x77c94ae5 (the id of 77c94ae5f, which froze the `abs(y) > x` form), drawn after the freeze: 150,000 random y in [1, 64) with x = 1, 149,910 under RN (exact rounding 146,998); 50,000 pairs with `abs(y) > x > 0`, 49,964 (48,820) | measured | `intervals` (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-direct` | Below 3/64 the ratio is formed as a quotient cut toward zero to 67 bits and its arctangent rounded once: 19,999 of 20,000 random pairs with ratios log-uniform from 2^-38 to 3/64 and divisors from 2^-10 to 2^10 under RN, RD and RU together (exact rounding 17,249); below 2^-40 the result is that cut quotient itself, exact: 17,983 of 17,983 pairs with ratios from 2^-62 to 2^-40 (the quotient rounded once 14,597), and the arctangent of the cut quotient from 2^-40 up, 2,017 of 2,017. As ATAN calls it (q = x exactly) the threshold is sharp: 1,000 of 1,000 rows per binade return x under RD for 2^-46 to 2^-41, none from 2^-40 up; this is `RC-chain-atan` | measured | `intervals` (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-model-direct` | With the direct path modelled: canary `chain-atan` 4,093, 4,096, 4,094 of 4,096 under RN, RD, RU (4,093, 3,418, 3,416), `chain-atan-reduced` (Excel's FPATAN(1, abs(x))) 4,093, 4,094, 4,095 (3,822, 3,922, 3,737), `random` 4,065 under 133f (4,014), `special` 1,286 (1,269); no canary row lost; 20,000 tiny-ratio pairs 20,000 under RN (18,581); 20,000 direct-path pairs 20,000 (18,611); deep walks unchanged | measured | canary, `intervals` (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-holdout-direct` | Seed 0xbad383a1 (the id of bad383a1a, which froze the direct path), drawn after the freeze: 60,000 random pairs with ratios from 2^-62 to 3/64, 60,000 under RN (the model before it 55,780) | measured | `intervals` (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-map` | As calc-func calls it, 4,194,304 rows each under RN; RD; RU (map.tsv, `x87-map/2`): `map-atan` (FPATAN(x, 1), x a binary64 with exponent -60 to 60) 4,193,698; 4,193,729; 4,193,768 (exact rounding, the model before dc-gj1cr.6's steps, 4,149,481; 3,804,008; 3,802,341); `map-atan-reduced` (FPATAN(1, m), m from 1 to 2^61) 4,193,381; 4,193,139; 4,193,563 (3,914,640; 4,005,093; 3,824,616); `map-atan2` (FPATAN(q, 1), an 80-bit q below 2^-26) every row under all three (4,194,304; 2,639,996; 2,640,655) | measured | map.tsv; the missed rows by `map --listed` |
| `X87.FPATAN.INTEL-6-60.VALUE-map-holdout` | The map shapes with seed 0xbad383a1 (fixed after bad383a1a froze the model), 1,048,576 rows each under RN; RD; RU (`holdout-bad383a1.tsv`): `map-atan` 1,048,418; 1,048,444; 1,048,408 (exact rounding 1,037,412; 950,526; 950,855); `map-atan-reduced` 1,048,342; 1,048,307; 1,048,416 (978,499; 1,000,855; 955,494); `map-atan2` every row (1,048,576; 660,165; 659,506) | measured | `map --seed` (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-negative` | With x < 0: for `abs(y) <= abs(x)` pi rounded to nearest at 67 bits less the angle of `abs(y)/abs(x)` cut to 67 bits, for `abs(y) > abs(x)` pi/2 at 67 bits plus the angle of `abs(x)/abs(y)` cut to 67 bits, the sign y's, rounded once: 24,866 of 24,868 and 5,131 of 5,132 random pairs under RN, RD and RU together (magnitudes 2^-20 to 2^20, ratios 2^-50 to 2^10); without the cut 24,816 and 5,065. Soft-Intel before this: 29,429 of 30,000 under RN, after 29,998; canary `random` 4,096 of 4,096 under 133f (4,065), 4,096, 4,095, 4,095 under 173f, 1b3f, 1f3f (4,060, 4,057, 4,059); `special` 1,287 (1,286); no canary row lost. Excel's chains never pass a negative divisor (ATAN2 divides first) | measured | `intervals`, canary (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-holdout-negative` | Seed 0xfaf82568 (the id of faf82568d, which froze the negative-divisor form), drawn after the freeze: 60,000 random pairs with x < 0, 59,999 under RN (the model before it 58,820) | measured | `intervals` (lane x87b) |
| `X87.FPATAN.INTEL-6-60.VALUE-table-polynomial` | The table path's residual is how r and its arctangent are formed: the denominator `x + c abs(y)` is cut toward zero to 67 bits before the division (r cut to 67 bits as before), and atan r is the polynomial `r + r^3 (G1 + G2 r^2 + G3 r^4 + G4 r^6)` cut toward zero to 67 bits (on its own binade); `T + A` is then exact and rounded once (on 4 of the 6 test rows RN, RD and RU are one value). Found from the probes: binned by r, the needed corrections double per binade of r (relative to r, not absolute); against the fraction of atan r on its 67-bit grid every missed row needs exactly minus that fraction (the 67-bit cut); the rows the cut leaves need +-1 unit only where atan r lies within 0.03 of a grid point, and those constraints on the pre-cut error E(r) are met by an odd polynomial of degree 9 with leading coefficient 1 (all 26,402 constraints of 3.5 million rows; degree 7 infeasible; a free linear term fits -0.13 +- 0.93 units of 2^-80 at abs(r) = 1/64, so the leading coefficient is 1). The error against atan r oscillates (sign changes near 64 abs(r) = 0.45, 0.72, 0.92), about 2^-72 relative; no Remez minimax (relative or absolute weight, domain 2^-12 to 1.25 2^-12) meets every constraint, so G is fitted: the max-margin centre of 48,042 constraints (6.5 million rows, one conflicting row dropped), `soft87::FPATAN_G`. On 3,000,000 fresh rows with q from 3/64 to 1 (half x = 1, half other divisors; fitted on the first 3.5 million only), RN, RD and RU together: 13,055 rows missed by the model before, 303 with the two cuts and the exact arctangent, 3 with the polynomial (each within 0.0005 of a 67-bit unit of the cut, the size of a 64-bit rounding inside the polynomial: open). The direct path (below 3/64) keeps the exact arctangent of the cut quotient: 399,943 of 400,000 random ratios from 2^-10 to 3/64 (cut at 68 to 79 bits or on absolute grids, no better); its 57 misses (9 below 1/64) are open | measured | `intervals` (lane x87c, scripts in its run folder) |
| `X87.FPATAN.INTEL-6-60.VALUE-model-polynomial` | The model with the polynomial (commit of this claim): deep walks 1,048,556 of 1,048,576 (1,047,479 before; gains 1,077, loses 0; the 20 left are ratios below 3/64, the direct path); `map-atan` 4,194,294; 4,194,295; 4,194,293 under RN; RD; RU (4,193,698; 4,193,729; 4,193,768); `map-atan-reduced` 4,194,267; 4,194,271; 4,194,274 (4,193,381; 4,193,139; 4,193,563); `map-atan2` every row (unchanged: below 3/64); the maps gain 4,418 rows and lose 2 (`fpatan-poly-lost.tsv`: a table ratio just above 3/64 under RN and an `abs(y) > x` row under RU, the polynomial's own evaluation residual); canary `random` 4,096 under every control word (4,095 under 1b3f and 1f3f before), `walk` 4,096, 4,096, 4,096 under 133f, 173f, 1b3f (4,094, 4,085, 4,091), `chain-atan` 4,096 each (4,093, 4,096, 4,094), `chain-atan-reduced` 4,096 each (4,093, 4,094, 4,095), `special` unchanged; no canary row lost | measured | deep, map, canary (lane x87c) |
| `X87.FPATAN.INTEL-6-60.VALUE-holdout-polynomial` | Seed 0x10ef1016 (the id of 10ef10169, which froze the polynomial), drawn after the freeze: `map-atan` 1,048,573; 1,048,576; 1,048,576 of 1,048,576 under RN; RD; RU (the model before 1,048,442; 1,048,429; 1,048,417; exact rounding 1,037,328; 950,887; 950,509), `map-atan-reduced` 1,048,570; 1,048,568; 1,048,568 (1,048,341; 1,048,302; 1,048,385; exact rounding 978,727; 1,001,567; 956,598) (`holdout-10ef1016.tsv`); `intervals` on fresh operands from the same seed, under RN: ATAN's shape, 250,000 x from 1/16 to 1 (both signs) 249,999 (before 249,314; exact rounding 241,774), 50,000 pairs with other divisors 49,998 (49,826; 48,369; both misses are ratios just below 3/64, the direct path) | measured | `map --seed`, `intervals` (lane x87c) |
| `X87.FPATAN.INTEL-6-60.VALUE-direct-series` | The direct path (ratio q from 2^-40 to 3/64, q the quotient cut to 67 bits) is `q - D`, exact, rounded once, with `z = q^2` rounded to nearest at 64 bits (ties to even or away alike), `D = cut67(q * cut67(z * RN64(g(z))))`, `g = (q - atan q)/q^3` as a series in z: on 400,000 random ratios from 2^-10 to 3/64 (x = 1, y a binary64), RN, RD and RU together, 57 rows missed by the exact arctangent, 25 by this form; z cut at 64 bits 97, rounded at 63, 65 or 66 bits 95, 53, 57; the difference cut at 67 to 70 bits loses about 6,300 of 100,176 informative rows. Rust model: RN 399,967 -> 399,987 of those rows; deep walks 1,048,556 -> 1,048,565 (gains 12, loses 3: `fpatan-direct-deep-lost.tsv`); `map-atan` 4,194,294; 4,194,295; 4,194,293 -> 4,194,301; 4,194,298; 4,194,296 under RN; RD; RU, `map-atan-reduced` 4,194,267; 4,194,271; 4,194,274 -> 4,194,276; 4,194,282; 4,194,282, `map-atan2` every row before and after (the maps gain 54 rows, lose 13: `fpatan-direct-map-lost.tsv`); canary unchanged (every FPATAN set 4,096 of 4,096, `special` the same). Holdout seed 0x4f018385 (after the freeze, 4f0183850): ATAN's shape, 200,000 ratios from 1/64 to 3/64, RN 199,972 -> 199,987, RN, RD and RU together 199,943 -> 199,976; other divisors, 200,000 ratios from 2^-10 to 3/64, RN 199,965 -> 199,968, together 199,930 -> 199,942. The misses left are open | measured | `intervals`, deep (lane x87c) |

## The AMD model of FPTAN (dc-gj1cr.7)

On AMD-23-1 the tiny-angle expression is `RN68(r C) / C`, rounded under the
instruction's rounding control. `C = 0xb9f25a5eef7c79a2c × 2^-67`. Adjacent
significands have the same sequence of rounding directions at all five tested
exponents from -1,000 to -35. The sequence constrains the product's constant.
Probes on both sides of the product's normalization boundary distinguish the
68-bit constant from wider candidates that fit the initial windows.

For wide operands, the instruction reduces the magnitude by the nearest
multiple of pi66/2, then uses the tangent or negative cotangent of the
remainder, depending on parity. Results with the original operand at
magnitudes from 2^63 agree in the 147,456 range probes. The firehorse and
kode-fi hardware digests agree for the eight comparable non-special
canaries. The six special-encoding digest differences belong to dc-r8tc9.

Held-out seed `2675977612` matches all 638,976 tiny RN/RD/RU results, up from
426,392. Above 1 in magnitude and below 2^63 it matches 812,304 of 835,584,
compared with 108,509 for exact mathematical tangent. The 2,375 observations
that shifted away from their hardware result are listed in
`hosts/dna-firehorse/fptan-tiny-raw-lost.tsv`. They use the reduced-angle
approximation, which remains with dc-gj1cr.7. The nine canary losses are in
`hosts/dna-firehorse/fptan-tiny-canary-lost.tsv`.

Held-out map seed `2228853169` matches 1,034,026 / 1,032,031 / 1,032,031 of
1,048,576 each under RN/RD/RU, from 1,034,026 / 795,722 / 795,722, with no
losses. All 40 selected worksheet TAN differences from the baseline were
confirmed by Touchstone Excel 16.0.20625.20142 and remained after the change.
They belong to dc-gj1cr.7's remaining reduced-angle calculation.

The small-angle model extends this ratio to `r P(r²) / Q(r²)` for
`|r| < 1/8`. Both fourth-degree polynomials have the same constant
`C`. A change in directed rounding at exponent -34 isolates the first
denominator term, near `-0.47062227941221746 C`. The remaining fitted
terms and the 68-bit Horner evaluation model the measured small-angle
results. The larger angles still use the exact tangent as an approximation.

With the model frozen, raw seed `3825309157` gives 114,686 to 29,666
mismatches in 4,325,376 observations, across signs, operands through
binade 62, and RN/RD/RU. Map seed `1266510307` gives
1,033,700 / 1,032,108 / 1,032,108 to
1,046,772 / 1,046,676 / 1,046,676 matches of 1,048,576 per mode.
The numerator and denominator move the quotient across the extended
rounding boundary on the 1,591 raw and 602 map losses, listed in
`hosts/dna-firehorse/fptan-small-lost.tsv`.

Live Excel 16.0.20625.20142 agrees with native AMD on all 87 worksheet
inputs. The software model goes from 1 to 51 matches. Of the 47
discriminating rows on fresh seed `3710404729`, it goes from 1 to 42.
For input `3fbf8efebfd0a532`, the change moves the stored result from the
Excel value `3fbfb82baefd8a72` to `3fbfb82baefd8a71`. That loss and
the ordinary reduced-angle residuals belong to dc-gj1cr.7.

Additional denominator threshold probes isolate the first coefficient's
68-bit significand `0xaf0574ac9e2788b64` in all 5,295 distinguishing
inputs across three binades. Independent numerator sweeps isolate
`0xcc3a370aa4a789270` in 1,230 distinguishing inputs across two
binades. Holding both fixed while fitting the higher terms extends the
68-bit ratio to `|r| < 1/2`.

After the freeze, raw seed `4169704329` reduces mismatches from 29,985
to 16,617 of 4,325,376. Map seed `1068384277` improves
1,046,739 / 1,046,775 / 1,046,775 to
1,047,731 / 1,047,775 / 1,047,775 of 1,048,576 per mode.
The 3,241 raw and 532 map losses cross rounding boundaries of the
reduced ratio or its reciprocal. See
`hosts/dna-firehorse/fptan-medium-lost.tsv`.

Live Excel agrees with native AMD on all 156 selected TAN inputs.
Soft-AMD matches 57 to 101, including 5 to 23 of 59 new discriminants
from seed `3038437867`. The five worksheet losses crossed the
binary64 store boundary and stay with dc-gj1cr.7, as do the remaining
larger reduced angles and exact higher coefficients.

| TAN input | Excel and before | After |
|---|---|---|
| `40b2de629b7ce85e` | `c015336696ba1801` | `c015336696ba1802` |
| `4087e3dd12a695eb` | `3ffda60c07d5e1f6` | `3ffda60c07d5e1f5` |
| `3fbf021bb21f7921` | `3fbf29289dfd90a5` | `3fbf29289dfd90a4` |
| `407fe0773b34050b` | `3ffec181126c1e66` | `3ffec181126c1e65` |
| `3ff4e7099dc236aa` | `400d8cc68590c140` | `400d8cc68590c141` |

For the paired fit, probe `r` and the exactly representable `pi66/2 - r`.
Their results constrain the same quotient from opposite sides. Of 1,048,576
candidate pairs, 240,985 distinguished nearby numerator and denominator
values. All measured pairs agreed with at least one combination in the
tested ranges, and 73,843 narrowed at least one range. The fit preserves
both linear coefficients and adjusts the six higher terms.

With the coefficients frozen, raw seed `3566870196` reduces mismatches from
16,446 to 11,235 of 4,325,376. Map seed `1658569193` goes from
1,047,735 / 1,047,742 / 1,047,742 to 1,048,022 / 1,048,021 / 1,048,021
matches of 1,048,576 per mode. The 181 raw and 23 map losses cross rounding
boundaries of the ratio or its reciprocal. See
`hosts/dna-firehorse/fptan-paired-fit-lost.tsv`. The exact higher coefficients
and the large-angle calculation remain with dc-gj1cr.7.

Live Excel agrees with native AMD on all 163 selected TAN inputs, and all
answers were stable after the change. Soft-AMD matches 101 to 119, with no
losses. Seven fresh discrepancies from seed `2208303652` include one gain.

In 47 of 64 adjacent-input windows above reduced magnitude 1/2, local
adjustments to the two polynomials reproduce all 192 RN/RD/RU answers.
The combined mismatch count goes from 340 to 25 across all 64 windows.
Across 96 more windows, a fit to the local constraints gives each correction
as `z⁴ (a + b z)`, for `z = RN68(r²)`. Adding these corrections to the
variable terms before their final 68-bit rounding extends the ratio through
pi/4. The coefficients were frozen before the next seeds were drawn.

Raw seed `4007237136` reduces mismatches from 11,137 to 4,448 of 4,325,376.
Map seed `3337827782` improves 1,048,032 / 1,048,014 / 1,048,014 to
1,048,345 / 1,048,324 / 1,048,324 matches of 1,048,576 per mode. The
2,084 raw and 344 map losses moved the ratio or its reciprocal across an
extended rounding boundary. See
`hosts/dna-firehorse/fptan-wide-fit-lost.tsv`. Exact reduced-angle evaluation
and these residuals belong to dc-gj1cr.7.

On 166 TAN inputs, native AMD agrees with Excel 16.0.20625.20142 and its
repeat readings. Soft-AMD matches 119 to 157 with no worksheet losses.
It gains all three new discriminants from worksheet seed `3051933005`.

### One ratio across the reduced interval (ast1, 2026-12-15)

On dna-firehorse (AMD-23-1, stepping 2, KVM, revision `0x1000065`), the same
two quartics work through pi/4. Let `z = RN68(r²)`. Evaluate P and Q by Horner,
rounding each multiplication and addition separately to nearest-even at 68
bits. Form `N = RN68(r P(z))` and round `N/Q(z)` or `-Q(z)/N` once under the
requested rounding control. This replaces the correction above 1/2.

The earlier fit put the coefficient of z⁴ in Q close to 2⁻¹⁹. Fixing it
at that value gives a monic denominator after scaling both polynomials
by 2¹⁹. With the measured constant and linear terms held fixed, each
polynomial has a quadratic tail starting at z². A larger numerator or a
smaller denominator increases the positive quotient and decreases its
reciprocal. So the nearest and downward results bound the rounded tails.
We used direct operands and representable complements against pi66/2,
retaining the exact reduced magnitude of each.

Local bounds at 96 magnitudes gave initial coefficient ranges. In the
searched ranges 2,000,000 operands left one denominator. With that denominator
fixed, another 10,000,000 left 6,622 numerators. Testing operands on which
the endpoint predictions differ narrowed those to 44 and then one. The
coefficients are in `soft87.rs`. Changing any one of the six higher
coefficients to either adjacent representable magnitude loses a hardware
answer. These extended operands distinguish the two highest terms.

| Change in magnitude | Operand | Control | Hardware and model | Changed model |
|---|---|---|---|---|
| P₄ next lower | `3ffebd0123d818ed720f` | `133f` | `3ffee8f417691fc553a8` | `3ffee8f417691fc553a7` |
| P₄ next higher | `3ffed338fda1c03385a6` | `133f` | `3fff8a9620181e609d6a` | `3fff8a9620181e609d69` |
| Q₄ next lower | `3ffeb6881c755ff80e07` | `133f` | `3ffedd6276bf0fc8ec8c` | `3ffedd6276bf0fc8ec8d` |
| Q₄ next higher | `3ffec6aafb53cfb15dec` | `173f` | `3ffefb4193b17c394382` | `3ffefb4193b17c394381` |

With AMD scoring and unchanged atlas hardware digests, random and walk
canaries went from 68 differences to zero in 36,864. The 256 deep walks
under RN went from 922 to zero in 1,048,576. The `map-tan` set (seed 1,
4,194,304 rows per mode) went from 903, 894 and 894 differences under
RN, RD and RU respectively to zero in each mode. Separate held-out probes
(seed `290335611`) went from 248,509 differences to zero in 75,497,472
results. Special encodings still differ on 72 of the 186 scored canary
cases (dc-r8tc9).

Excel for Windows 16.0.20625.20206 on Ryzen 7 4800H confirmed all 83
worksheet differences selected before the fix or on independent inputs.
Soft-AMD went from zero to 83 matches (61 TAN, 9 COS, 12 SIN, 1 BESSELJ).
Native AMD matched all 83. The input words, replies and probe records are
in `dna-firehorse:~/codex-runs/ast1/run51/` (dc-gj1cr.7).

## The Intel model of FPTAN (dc-gj1cr.7)

`Soft-Intel` and `Hybrid-Intel` answer FPTAN by reducing `abs(x)` by pi/2 with the 66-bit pi
(exactly), then sin r and cos r each cut toward zero to 67 bits (below 1/4 from z = r^2 cut to 67
bits, `VALUE-small-evaluation`; from 1/4 through a table,
`VALUE-table-centred`, `VALUE-table-corrections`, `VALUE-table-cosine`, `VALUE-table-minimax`,
`VALUE-table-square`) and their quotient, `S/C` or `-C/S` for an odd
quotient, rounded once (calc-func `soft87::fptan_intel`, `sincos_reduced_intel`). The reduction covers every finite magnitude
below 2^63. At and beyond 2^63 the input stays in ST(0) (`RANGE-2p63`).

### Reduction and directed rounding (2026-12-27, INTEL-6-60)

Both 67-bit significands can have the same odd part. More generally the quotient
terminates within 67 bits if the denominator's odd part divides the numerator.
Always setting the sticky bit made directed rounding wrong in those cases. The
operands `3fff:c90fdaa22168c235` and `4000:c90fdaa22168c235` give −2^65 and
2^-64 respectively in all four modes. The same cancellation occurs for small
powers of two without reduction.

* Fresh constructed set, no random seed. For each exponent e from 1 through 61
  and p from 0 through 32 solve `k PI66 ± 2^p = m 2^(e+2)` with k the least
  nonnegative residue modulo 2^(e+2). Keep 64-bit normalized m and k with more
  than one set bit. Test both signs. Of 802 rows, 802 differed before (401 RD,
  401 RU) and 0 after across RN, RD and RU.
* Seed `0x7a271`, 262,144 signed operands with significand within 128 units of
  FLDPI and exponent 1 through 32. Differences fell from 1,039 to 0 rows.
* The atlas previously gave no Intel result for [2^62, 2^63). The unreduced
  series overflowed on `403d:ffffffffffffffff` with assertions enabled. It now
  gives `3fff:ea57f75b8bfebb70` to nearest. On 1,048,576 random signed inputs
  in this binade (seed `0x7a272`), 13 differed in any mode after extending the
  reduction (6 RN, 7 RD, 7 RU).

### Rounding inside the trigonometric polynomials (2026-12-27)

For z the square cut to 67 bits, each Horner step now cuts the product to 67
bits and rounds the sum to nearest even at 64 bits. In the table path form
`sin d = RN64(d − cut67(d cut67(z Q)))`. The two cuts before subtracting from d
matter at 64-bit midpoints. The cosine correction remains `RN64(z P)`.

The 67-bit leading coefficients are the nearest roundings of the original
minimax constants for cos(x) and sin(x)/x. Holding those fixed, solve again for
equal alternating errors at the interior extrema. This gives H and Q. In P
include the outer endpoint at 65/1024. The last two coefficients of P and the
last four of G are fits. For each probe where adjacent roundings of a polynomial
give different tangents, use the hardware answer to select a side of the midpoint.
Undo the preceding cut product and repeat one level down. The fits use the
interior of the resulting intervals, with the coefficients rounded to 67 bits.
The evidence does not determine all their bits. This supersedes the earlier
inference that the constants must be wider than 67 bits.

Fresh inputs on INTEL-6-60, both signs, counting any difference under RN, RD or
RU once. The baseline includes the reduction and quotient fix above. The first
two sets use linear interpolation from a uniform 63-bit fraction. The last two
use uniform exponents and full 64-bit significands.

| Seed | Magnitude | Rows | Differed before (RN, RD, RU) | Any mode before | Any mode after |
|---|---|---:|---|---:|---:|
| `0x7a273` | [1/32, 1/4) | 2,097,152 | 27, 36, 36 | 63 | 0 |
| `0x7a274` | [1/4, pi/4) | 2,097,152 | 11, 12, 12 | 23 | 0 |
| `0x7a275` | [1, 2^62) | 2,097,152 | 11, 9, 9 | 20 | 0 |
| `0x7a276` | [2^62, 2^63) | 1,048,576 | 6, 5, 5 | 11 | 0 |

### Earlier measurements

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.FPTAN.INTEL-6-60.VALUE-sincos-cut67` | Below 1/4 in magnitude, FPTAN is `cut67(sin x) / cut67(cos x)` rounded once: 63,000 of 63,000 random operands from 2^-40 to 2^-20 and 5,000 of 5,000 from 2^-12 to 1/4 under RN, RD and RU together; per binade (positive x, 6,666 each) every row from 2^-12 to 2^-8, then 6,665, 6,663, 6,662, 6,631 from 2^-7 to 2^-4, and about 98.5% in [1/8, 1/4) (exact rounding 92% everywhere). Rounding sin or cos to nearest, or cutting at 66 or 68 bits, scores lower (4,770 of 5,000 at best); the window found by the walks (about 0.15 ulp at every size, `VALUE-walks`) is the two cuts. The rows missed from 2^-7 up are sin's and cos's own evaluation, open | measured | `intervals` on random operands (lane x87b, scripts in its run folder) |
| `X87.FPTAN.INTEL-6-60.RC-tiny-explained` | The form explains `RC-tiny`: below 2^-32 sin x cut to 67 bits is x less one unit of its 67th bit and cos x cut is 1 - 2^-67, so the quotient lies just below x: RN returns x and the direction toward zero one unit less; 24,000 of 24,000 operands from 2^-40 to 2^-33 under the three control words (exact rounding 3,000) | measured | same |
| `X87.FPTAN.INTEL-6-60.EDGE-table-quarter` | From 1/4 up another path: the error jumps every 1/16 of x in [1/4, 1/2) (a table), and the sin/cos form scores 91% there and 85% in [1/2, pi/4), against 89% for the exact rounding: found in the next line | measured | `intervals`, 40,000 operands per binade |
| `X87.FPTAN.INTEL-6-60.VALUE-table-centred` | From 1/4 to pi/4 the error jumps at multiples of 1/16 in [1/4, 1/2) and of 1/8 in [1/2, pi/4): four intervals per binade. With `c` the centre of x's interval (x cut to 3 significant bits plus half its last place), `sin c` and `cos c` rounded to nearest at 67 bits and `r = x - c`, the sine and cosine are `S = sin c cos r + cos c sin r`, `C = cos c cos r - sin c sin r` (with exact sin r, cos r), and the result is `cut67(S) / cut67(C)` rounded once, as below 1/4: 76,994 of 80,000 random operands of [1/4, pi/4) (both signs) under RN, RD and RU together (exact rounding 71,510), 78,563 under RN (75,791). The interval starts instead of centres, table values at 64, 66 or 68 bits or cut, sin r and cos r cut or rounded at 64, 67 or 68 bits, or the four products cut at 67 or 68 bits all score lower (3,861 of 4,000 for the form, the best variant 3,677). The 3.8% left is open | measured | `intervals` (lane x87b) |
| `X87.FPTAN.INTEL-6-60.VALUE-holdout` | Seed 0xc6d7ca64 (the id of c6d7ca642, which froze the form), drawn after the freeze: 950,000 random operands from 2^-40 to 1/4, both signs, 949,767 under RN (exact rounding 904,098) and 949,548 under RN, RD and RU together | measured | `intervals` (lane x87b) |
| `X87.FPTAN.INTEL-6-60.VALUE-table-corrections` | In the table path sin r enters the products rounded to nearest at 64 bits (a multiplier operand, as F2XM1's t64), and the corrections `cos c sin r - sin c (1 - cos r)` and `sin c sin r + cos c (1 - cos r)` are each cut toward zero to 67 bits before they are added to sin c and cos c (then both cut to 67 bits and divided, as before): 39,200 of 40,000 random operands of [1/4, pi/4) under RN, RD and RU together, against 38,506 for the form without those two steps (the corrections cut alone 38,595, sin r rounded alone 38,980; ties away 39,200 as well) | measured | `intervals` (lane x87b) |
| `X87.FPTAN.INTEL-6-60.VALUE-reduction` | Above pi/4 the operand is reduced by pi/2 with pi rounded to nearest at 66 bits (`0x3243F6A8885A308D3 * 2^-64`; at 67 and 68 bits the same value, cut at 66 bits as well), exactly: k the nearest integer to `abs(x) / (pi66/2)`, `r = abs(x) - k pi66/2`; then sin r and cos r as below pi/4, and `-C/S` for an odd k. On 30,000 random operands with `abs(x)` from 1 to 2^12 (both signs) under RN, RD and RU together: r below 1/4, 4,475 of 4,509 (even k) and 5,311 of 5,349 (odd); r from 1/4, 9,466 of 9,669 and 10,285 of 10,473; with the exact pi 717 of 9,858 rows with r below 1/4; the exact tangent rounded once 4,246 of 30,000. Soft-Intel (soft87) on the same operands: 29,776 under RN | measured | `intervals` (lane x87b); SDM vol. 1 8.3.8 documents the 66-bit pi |
| `X87.FPTAN.INTEL-6-60.VALUE-holdout-reduction` | Seed 0x8762b3b7 (the id of 8762b3b79, which froze the reduction), drawn after the freeze: 50,000 random operands with `abs(x)` from 1 to 2^12, Soft-Intel equal to the hardware on 49,608 under RN. From 2^12 to 2^62 the model applies the same reduction (the SDM's 66-bit pi); measured since in `VALUE-reduction-large` | measured | `intervals` (lane x87b) |
| `X87.FPTAN.INTEL-6-60.VALUE-holdout-table` | Seed 0x5335b75a (the id of 5335b75ae, which froze the table path), drawn after the freeze: 200,000 random operands of [1/4, pi/4), both signs, 196,200 under RN (exact rounding 189,402) | measured | `intervals` (lane x87b) |
| `X87.FPTAN.INTEL-6-60.VALUE-model-table` | With the table from 1/4: deep walks 1,045,076 of 1,048,576 (gains 5,374 and loses 1,278 rows against the model below 1/4 alone); 480,000 random operands from 2^-12 to pi/4, 478,156 under RN; canary `random` 4,089 under 133f and 4,091 under 173f, 1b3f, 1f3f, `walk` 4,048 (133f). Lost rows (deep steps and 73 canary rows) in `fptan-table-lost.tsv` | measured | deep, canary, `intervals` (lane x87b) |
| `X87.FPTAN.INTEL-6-60.VALUE-map` | As TAN calls it (`map-tan`: the FPREM1 remainder, a 64-bit significand with exponent -62 to -1, below FLDPI / 4 in magnitude), 4,194,304 rows under RN; RD; RU: 4,192,295; 4,192,229; 4,192,229 with the table corrections (4,191,082; 4,191,050; 4,191,050 before them, which lose 422, 404, 404 rows to them and gain 1,635, 1,583, 1,583; exact rounding, the model before dc-gj1cr.7's steps, 4,063,402; 2,098,838; 2,098,838). Deep walks 1,045,076 -> 1,046,337 (gains 1,739, loses 478); lost rows in `fptan-corrections-lost.tsv` | measured | map.tsv (`x87-map/2`) |
| `X87.FPTAN.INTEL-6-60.VALUE-map-holdout` | `map-tan` with seed 0x5335b75a (fixed after 5335b75ae froze the model), 1,048,576 rows under RN; RD; RU: 1,047,750; 1,047,822; 1,047,822 (exact rounding 1,015,757; 524,507; 524,507; `holdout-5335b75a.tsv`) | measured | `map --seed` (lane x87b) |
| `X87.FPTAN.INTEL-6-60.VALUE-model` | The model below 1/4 (c6d7ca642): deep walks 1,040,980 of 1,048,576 (exact rounding 1,004,773; gains 36,486 and loses 279 rows, listed per walk in `fptan-small-deep-lost.tsv`); 480,000 random operands from 2^-12 to pi/4 (both signs), 475,384 under RN (459,830); canary `random` 4,090 of 4,096 under 133f (3,883) and 4,089 under 173f, 1b3f and 1f3f (3,154), `walk` 3,963 (3,943), `special` unchanged; no canary row lost | measured | deep, canary, `intervals` (lane x87b) |
| `X87.FPTAN.INTEL-6-60.VALUE-small-evaluation` | Below 1/4 the residual of `cut67(sin x) / cut67(cos x)` is rounding inside the evaluation, not a smooth error: in a window of x 10^-4 wide no constant pair of sine and cosine errors fits (97,653 of 100,000 at best), and operands with 16-bit significands (x^2 exact) miss as often (1.28% against 1.44% in [1/8, 1/4)). The form: `z = x^2` cut toward zero to 67 bits; `1 - cos x` is `z` times `(1 - cos x)/x^2` (a series in z) rounded to nearest at 64 bits, cut to 67 bits; `x - sin x` is x times (`z` times `(x - sin x)/x^3` rounded to 64 bits) rounded to 64 bits, cut to 67 bits; then `1 - W` and `x - D` exact and cut to 67 bits as before. On cosine-decided rows z rounded to nearest or cut at 64 to 68 bits, or W rounded from the exact `1 - cos x`, explain at most half of the rows that need C changed; this form 23,340 of 23,388 (q rounded ties away the same). 1,000,000 random operands from 2^-7 to 1/4 (both signs), RN, RD and RU together: 991,531 -> 999,866 (the exact sine with this cosine leaves 3,149 misses, this form 134); per binade 2^-6, 2^-5, 2^-4, 2^-3: 63,849 -> 63,856 of 63,866; 128,693 -> 128,808 of 128,832; 257,800 -> 258,694 of 258,735; 508,703 -> 516,022 of 516,081; 300,000 operands from 2^-40 to 2^-8 every row before and after. The 134 left (and the 7 deep-walk rows lost) are open: the two series' own approximation error is not modelled. The table path (from 1/4) does not improve with these forms for sin d and 1 - cos d (97,961 of 100,000 for the earlier form, at most +93 of 60,000 for 48 variants); its misses are lowest at the interval centres and highest at about 0.6 of the half-width, open | measured | `intervals` (lane x87c, scripts in its run folder) |
| `X87.FPTAN.INTEL-6-60.VALUE-tiny-exact` | Below 2^-68 in magnitude FPTAN returns the operand itself, exact, under RN, RD and RU: 40 of 40 random operands per exponent from -120 to -69 and at -200, -500, -1000, -5000, -16000, -16381, -16382 return x under RD; from -68 to -34 none does (one unit less, `RC-tiny`); a pseudo-denormal operand comes back normalized. The model of `VALUE-small-evaluation` with this threshold: `map-tan` 4,192,926; 4,192,880; 4,192,880 under RN; RD; RU (4,192,295; 4,192,229; 4,192,229 before; gains 637, 661, 661, loses 6, 10, 10: `fptan-small-eval-lost.tsv`); canary `random` 4,091 under 173f, 1b3f, 1f3f (4,090), `walk` 4,070 under 133f (4,069), `special` 19, 19, 19 under 173f, 1b3f, 1f3f (19, 15, 19); no canary row lost | measured | `intervals`, map, canary (lane x87c) |
| `X87.FPTAN.INTEL-6-60.VALUE-holdout-small-evaluation` | Seed 0xad5a5c77 (the id of ad5a5c77b, which froze the small-path evaluation and the 2^-68 threshold), drawn after the freeze: 500,000 random operands from 2^-7 to 1/4 (both signs), RN 499,966 (the model before 497,875; exact rounding 479,738), RN, RD and RU together 499,930 (495,726); 100,000 operands log-uniform from 2^-80 to 2^-8 every row (before as well); `map-tan` 1,048,226; 1,048,230; 1,048,230 of 1,048,576 under RN; RD; RU (1,048,073; 1,048,052; 1,048,052; exact rounding 1,015,697; 525,157; 525,157) | measured | `intervals`, `map --seed` (lane x87c) |
| `X87.FPTAN.INTEL-6-60.VALUE-reduction-large` | With the probe's exact tangent now reduced by pi/2 (`soft87::exact_tan`, a 320-bit pi/2 in integer arithmetic; checked against an independent 700-bit evaluation on 3,000 random operands from 1 to 2^63 and 2,000 next to multiples of pi/2: the 64-bit floor equal on all, tails within 9 units of 2^-64 ulp), the model (the 66-bit pi reduction of `VALUE-reduction`) is measured above 2^12: random operands (both signs), RN: 19,830 of 19,961 from 2^12 to 2^32, 29,818 of 30,039 from 2^32 to 2^62, 992 of 1,000 from 1 to 2^12; the exact rounding 0, 0 and 194 of them. The misses are the remainder's table and small paths (`VALUE-table-centred`, `VALUE-small-evaluation`) | measured | `intervals` (lane x87c) |
| `X87.FPTAN.INTEL-6-60.VALUE-table-cosine` | In the table path (from 1/4) `1 - cos d` (`d = r - c`) is not the series: it is `z P(z)`, `z = d^2`, with P a cubic in z (cos d of degree 8 in d), and the four products `cos c sin d`, `sin c (1 - cos d)`, `sin c sin d`, `cos c (1 - cos d)` are each cut to 67 bits before the two corrections are formed. Found from probes: the table, the combination and the cuts are exact for `abs(d)` up to 2^-12 (0 misses in about 100,000 rows); the misses start at 2^-11 and peak (3.5%) at 2^-6; sin d rounded to 64 bits stays (it beats the exact sine and 63 or 65 bits); a relative error of `1 - cos d` near -2^-57 removes most misses at `abs(d)` below 2^-6 and none above 2^-5.5; per row the feasible absolute error of `1 - cos d` (87,021 informative rows from 1,054,972) traces an oscillating curve, about -2^-70.4 at `abs(d)` = 2^-6 and +2^-70.5 at 2^-5, that a quintic in z with the z^5 coefficient of a cubic P fits (86,528 rows; the free quintic 86,474, its z^5 coefficient within 1.4% of the cubic's). P's coefficients, 67 bits each, are `soft87::FPTAN_TABLE_P` (fitted). Before -> after, Soft-Intel equal to the hardware: 200,000 random operands of [1/4, pi/4) RN 197,909 -> 199,950 (RN, RD and RU together, the same form in the lane's scripts, 195,829 -> 199,893); 300,000 fresh operands of [0.0001, pi/4) RN 297,793 -> 299,935; deep walks 1,046,957 -> 1,048,511 of 1,048,576 (gains 1,573, loses 19); `map-tan` RN; RD; RU 4,192,926; 4,192,880; 4,192,880 -> 4,194,253; 4,194,233; 4,194,233 of 4,194,304 (gains 4,074, loses 41); canary `random` 4,096 of 4,096 under every control word (4,091 to 4,093), `walk` 4,070; 4,073; 4,073 -> 4,095; 4,096; 4,096 (loses one row); `special` unchanged. Lost rows: `fptan-table-cosine-lost.tsv`, `fptan-table-cosine-deep-lost.tsv`. Every miss left on the 200,000 rows is fixed by moving sin d one unit of its 64-bit rounding, several at near-ties: sin d is a polynomial too (open), as are P's exact constants | measured | `intervals`, deep, map, canary (lane x87d, scripts in its run folder) |
| `X87.FPTAN.INTEL-6-60.VALUE-holdout-table-cosine` | Seed 0xae70a9c4 (the id of ae70a9c4e, which froze the table-path cosine polynomial), drawn after the freeze: 200,000 random operands of [1/4, pi/4) (both signs) RN 197,941 -> 199,936; `map-tan` 1,048,219; 1,048,236; 1,048,236 -> 1,048,562; 1,048,556; 1,048,556 of 1,048,576 under RN; RD; RU (exact rounding 1,015,769; 525,234; 525,234; `holdout-ae70a9c4.tsv`) | measured | `intervals`, `map --seed` (lane x87d) |
| `X87.FPTAN.INTEL-6-60.VALUE-table-minimax` | The table path's two polynomials are minimax approximations on `abs(d)` up to 65/1024 (1/16 + 1/1024), not fits: with `z = d^2`, `1 - cos d = z P(z)` with P the cubic of least absolute error of cos d, and `d - sin d = d z Q(z)` with Q the cubic of least relative error of sin d (Remez; coefficients rounded to 67 bits, `soft87::FPTAN_TABLE_P`, `FPTAN_TABLE_Q`); sin d enters as `RN64(d - d z Q(z))` and `1 - cos d` as `RN64(z RN64(P(z)))` (multiplier operands, as below 1/4). Found from probes: the error of `1 - cos d` per row (191,442 informative rows) and the sine's error at 5,184 operands whose sin d lies within 0.004 of a unit of a 64-bit rounding midpoint both equioscillate like a degree-5 Chebyshev polynomial; fitted coefficients match the minimax ones once the interval is widened by the factor (65/64)^2 in z (fitted `T` 1.0315 for P, 1.028 to 1.036 for Q), and the minimax P with no fitted constant explains more rows than any fit (190,871 against 190,759). Before -> after (`VALUE-table-cosine`'s fitted cubic -> this), Soft-Intel equal to the hardware under RN: 200,000 random operands of [1/4, pi/4) 199,950 -> 199,988; 300,000 of [0.0001, pi/4) 299,935 -> 299,979; the 200,000 of the 0xae70a9c4 holdout 199,936 -> 199,991; RN, RD and RU together (lane scripts) 199,893 -> 199,974, 199,869 -> 199,981, near-tie operands 4,774 -> 5,138 of 5,184; deep walks 1,048,511 -> 1,048,551 of 1,048,576 (gains 46, loses 6); `map-tan` 4,194,253; 4,194,233; 4,194,233 -> 4,194,280; 4,194,270; 4,194,270 of 4,194,304 (gains 112, loses 11); canary `random` and `walk` every row under every control word (`walk` 133f 4,095 -> 4,096), `special` unchanged, no canary row lost. Lost rows: `fptan-table-minimax-lost.tsv`, `fptan-table-minimax-deep-lost.tsv`. The map's remaining misses are mostly the small path below 1/4 (its series are not yet minimax polynomials) | measured | `intervals`, deep, map, canary (lane x87d, scripts in its run folder: remez2.py, tmodel4.py) |
| `X87.FPTAN.INTEL-6-60.VALUE-holdout-table-minimax` | Seed 0x5890d64c (the id of 5890d64c1, which froze the minimax polynomials), drawn after the freeze: 200,000 random operands of [1/4, pi/4) (both signs) RN 199,946 -> 199,987 (against ae70a9c4e's cubic fit); `map-tan` 1,048,563; 1,048,555; 1,048,555 -> 1,048,567; 1,048,570; 1,048,570 of 1,048,576 under RN; RD; RU (exact rounding 1,015,739; 525,814; 525,814; `holdout-5890d64c.tsv`) | measured | `intervals`, `map --seed` (lane x87d) |
| `X87.FPTAN.INTEL-6-60.VALUE-small-minimax` | Below 1/4 the two series of `VALUE-small-evaluation` are minimax polynomials too: `(1 - cos x)/x^2` and `(x - sin x)/x^3` are quintics in `z = x^2` on `abs(x)` up to 65/256 (1/4 widened by 65/64, as the table path's 1/16), H of least absolute error in cos x, G of least relative error in sin x (`soft87::FPTAN_SMALL_H`, `FPTAN_SMALL_G`), with the same roundings (z cut to 67 bits, H and G rounded to 64 bits as multiplier operands). On 1,000,000 random operands of [2^-7, 1/4), RN, RD and RU together (lane scripts): the series 999,860; minimax on 65/256 999,964, on 1/4 999,952; quintic H alone 999,958; sextics no better than the series; the established roundings stay best (774,523 of 774,558 rows from 1/16, other z, W and D forms 772,666 at most). The constants are carried at 128 bits: rounding G's to 67, 70 or 72 bits loses 58, 39 or 1 rows, H's to 67 bits 10 (the hardware's constants are wider than 67 bits); the table path's P and Q are carried the same way (`VALUE-table-minimax`). Before -> after (5890d64c1 -> this), Soft-Intel equal to the hardware under RN: the 1,000,000 operands of [2^-7, 1/4) 999,925 -> 999,974; 300,000 of [0.0001, pi/4) 299,979 -> 299,988; 200,000 of [1/4, pi/4) 199,988 -> 199,988 and the 0x5890d64c holdout's 200,000 199,987 -> 199,986; deep walks 1,048,551 -> 1,048,568 of 1,048,576 (gains 17, loses 0); `map-tan` 4,194,280; 4,194,270; 4,194,270 -> 4,194,297; 4,194,291; 4,194,291 of 4,194,304 (gains 67, loses 8: `fptan-small-minimax-lost.tsv`); canary every `random` and `walk` row under every control word before and after | measured | `intervals`, deep, map, canary (lane x87d: remez3.py, small_eval.py, small_bits.py) |
| `X87.FPTAN.INTEL-6-60.VALUE-table-square` | In the table path (from 1/4) `z = d^2` is cut to 67 bits before it enters P, Q and the product `z RN64(P(z))`, as below 1/4 (`VALUE-small-evaluation`); P and Q stay the minimax cubics of `VALUE-table-minimax`. Found from the misses: 23 of the 25 rows of 200,000 random operands of [1/4, pi/4) the model missed lay just above a 64-bit rounding midpoint of `z RN64(P)` (0.001 to 0.07 of a unit, all on one side), the other two at a midpoint of sin d. RN, RD and RU together (lane scripts): x87d's 200,000 of [1/4, pi/4) 199,975 -> 199,998 (z cut to 68 bits 199,988, to 66 bits 199,983, the product cut to 67 or 68 bits before its rounding 199,974 or 199,978); the cut only in the product or only in P and the product score the same. Holdout (seed 0x87e0a001, drawn after the form was fixed): 200,000 of [1/4, pi/4) 199,980 -> 199,998. Soft-Intel equal to the hardware: deep walks 1,048,568 -> 1,048,576 of 1,048,576; `map-tan` RN; RD; RU 4,194,297; 4,194,291; 4,194,291 -> 4,194,299; 4,194,300; 4,194,300 of 4,194,304 (gains 21, loses 1: `fptan-table-square-lost.tsv`, a row whose sin d lies at its rounding midpoint); canary unchanged under every control word. The rows left are near-ties of the polynomials' 64-bit roundings (sin d here; H and G below 1/4): the hardware's polynomial values differ from the exact evaluation by up to about 0.004 of a unit of 64 bits | measured | `intervals`, deep, map, canary (lane x87e: table_miss.py, table_var.py in its run folder) |
| `X87.FPTAN.INTEL-6-60.VALUE-holdout-small-minimax` | Seed 0x2e2b7f94 (the id of 2e2b7f942, which froze the small path's minimax polynomials), drawn after the freeze: 300,000 random operands of [2^-7, 1/4) (both signs) RN 299,983 -> 299,997 (against 5890d64c1); `map-tan` 1,048,569; 1,048,569; 1,048,569 -> 1,048,574; 1,048,576; 1,048,576 of 1,048,576 under RN; RD; RU (exact rounding 1,015,702; 525,086; 525,086; `holdout-2e2b7f94.tsv`) | measured | `intervals`, `map --seed` (lane x87d) |
| `X87.FPTAN.INTEL-6-60.VALUE-reduction-minimax` | Above pi/4 (the 66-bit pi reduction of `VALUE-reduction`, then the paths below pi/4) the minimax polynomials carry over: fresh random operands (both signs), Soft-Intel equal to the hardware under RN, the model before lane x87d -> after 2e2b7f942: 100,000 with `abs(x)` from 1 to 2^12 99,313 -> 99,991; 50,000 from 2^12 to 2^62 49,650 -> 49,998 | measured | `intervals` (lane x87d) |

## Intel call shapes on 2026-12-27

On INTEL-6-60, `x87-atlas map --seed 0x2726abcd --rows 1048576` gave the
same input and hardware digests in the two runs. Each count below is the
number of differences in 1,048,576 rows. Each triple is RN, RD, RU.

| Shape | At 24077806cf | At 6d9edfdb3 |
|---|---|---|
| map-exp | 139, 122, 149 | 0, 0, 0 |
| map-pow2 | 156, 178, 160 | 0, 0, 0 |
| map-tan | 0, 2, 2 | 0, 0, 0 |
| map-atan | 0, 1, 1 | 0, 0, 0 |
| map-atan-reduced | 10, 10, 8 | 0, 0, 0 |
| map-atan2 | 0, 0, 0 | 0, 0, 0 |
| map-ln, map-log10, map-pow (each) | 0, 0, 0 | 0, 0, 0 |

## Intel FSINCOS (dc-gj1cr.8)

FSINCOS takes the two sums before FPTAN cuts each to 67 bits for division.
Use the low two bits of the multiple of pi66/2 to select the signs and swap
the results, then round each sum with its own sticky bit. Below 2^-68 in
magnitude the sine is the operand and the cosine is one. The canary counts
a row only if both values and the push agree. The shared reduction and sums
leave 0 differences on the 7,340,032 FPTAN inputs of 0x7a273 through 0x7a276.

For these fresh comparisons on INTEL-6-60 the baseline is the atlas's
128-bit sine and cosine series rounded once. For magnitudes from 1 to 2^63
the comparison driver first used the atlas's 320-bit pi/2 reduction from
`exact_tan`, retaining both quadrant bits. The old series alone requires a
small argument. Count a row if either answer differs in RN, RD or RU.

| SplitMix64 seed | Distribution | Rows | Before | After |
|---|---|---:|---:|---:|
| `0x8a273` | 2026-12-27 capture distribution | 1,048,576 | 548,726 | 0 |
| `0x8a274` | both signs, exponent -80 through 62 | 1,048,576 | 579,080 | 0 |

The atlas canary matched all 4,096 random rows under each of six control
words, all 4,096 walks under RN, RD and RU and all 4,096 wide inputs under
RN. On the special set 11 of 47 differed under each control word.

## Intel FSIN and FCOS (dc-gj1cr.8)

FSIN and FCOS can differ from FSINCOS on the same input. On INTEL-6-60
this occurs below 1/4 in the magnitude of the reduced angle. There the
standalone instructions evaluate the two halves of H and G separately.
For `z = cut67(r r)`, `v = cut67(z trunc64(z))`, evaluate the polynomials
of the even and odd coefficients in v, rounding each Horner sum to 64 bits.
Add the products with z and v respectively, each cut to 67 bits. For H,
cut the result to 67 bits to get the cosine correction. For G, round to
64 bits before multiplying by r and cutting to 67 bits. Select the signs
and exchange the results according to the quadrant before final rounding.

The two paths constrain the same G. Varying the last four coefficients
within the earlier FPTAN intervals and applying the new FSIN constraints
gave 0 differences on 21,294 selected FSIN rows near the two halves'
rounding boundaries and 0 on 131,077 earlier FPTAN probes. After the
change, 0 of 2,097,152 fresh FPTAN inputs on [1/32, 1/4) in magnitude
differed (seed `0x8a27a`), as before. Both FSINCOS sets above still gave
0 differences, as did a further 1,048,576 rows with seed `0x8a279`.

Fresh rows differing under any of RN, RD or RU, with the same baseline as
FSINCOS above. The two shorter ranges draw uniformly with both signs.

| Instruction | Seed | Distribution | Rows | Before | After |
|---|---|---|---:|---:|---:|
| FSIN | `0x8a275` | 2026-12-27 capture | 2,097,152 | 1,038,051 | 0 |
| FCOS | `0x8a276` | 2026-12-27 capture | 2,097,152 | 1,018,126 | 0 |
| FSIN | `0x8a277` | [1/32, 1/4) | 2,097,152 | 8,037 | 0 |
| FCOS | `0x8a278` | [1/32, 1/4) | 2,097,152 | 28,779 | 0 |

## Intel FYL2XP1 (dc-gj1cr.8)

As with FYL2X, y can distinguish consecutive 67-bit values of the
logarithm. The measured value predicted the product with an independent y
on all 400,000 initial rows (INTEL-6-60, seed 808). Below 1/8 in magnitude
the first product uses x directly, `a = cut67(x log2(e))`. The reduction
uses `d = cut67(2 + x)`, `z = (d - 2) / d`, then `s = cut67(a - a z)`.
Keeping x in the numerator of z instead produced a bias, about twice
as large for positive x as for negative x. The different spacing on the
two sides of 2 accounts for this. From 1/8, including -1/8, use 1 + x
with all its bits in the FYL2X table. The two paths share the corresponding
FYL2X polynomials and the product with y.

Fresh SplitMix64 samples on INTEL-6-60. Counts compare the former 128-bit
series rounded once with the Intel model. A row differs if RN, RD or RU
differs. The last three sets use a random exponent and significand and
both signs for x, then y with exponent -8 through 7.

| Seed | Inputs | Rows | Before | After |
|---|---|---:|---:|---:|
| `0x8b06` | 2026-12-27 capture distribution | 2,097,152 | 442,646 | 0 |
| `0x8b07` | exponents -68 through -4 | 1,048,576 | 216,115 | 0 |
| `0x8b08` | exponents -4 through -2 within [sqrt(1/2) - 1, sqrt(2) - 1] | 1,048,576 | 207,618 | 0 |
| `0x8b09` | exponents -300 through -59 | 262,144 | 32,375 | 0 |

In the atlas canary 0 of 4,096 random rows differed under each control
word. In the walk, 0 of the 3,072 modelled rows differed under each of RN,
RD and RU. The guard excludes 1,024 rows. Special encodings and extended
underflow and overflow are outside these claims.

## Intel results at the extended exponent limits (2026-12-27)

A normal significand rounded to 64 bits and then shifted into the
subnormal range can round twice. Round once at the final exponent,
retaining a carry into the least normal. On overflow, directed rounding
toward zero in magnitude gives the greatest finite magnitude. FPTAN
returns the tiny input itself, normalizing a pseudo-denormal.

On INTEL-6-60 each set below starts SplitMix64 at `0x8c01` and has
65,536 inputs with random significands and signs. Count a row once
if RN, RD or RU differs. The baseline is the ordinary-input model
above, which flushes extended subnormal results.

| Instruction | Sets | Rows | Before | After |
|---|---|---:|---:|---:|
| F2XM1 | Subnormal x, then x in the lowest three normal binades | 131,072 | 75,358 | 0 |
| FPTAN | Subnormal x | 65,536 | 65,536 | 0 |
| FPATAN | Subnormal y, tiny normal y divided by a larger x, very widely separated exponents | 196,608 | 147,146 | 0 |
| FYL2X | Subnormal y, tiny normal y with x near 1, y in the top four binades with x at least 2^10 | 196,608 | 164,108 | 0 |
| FYL2XP1 | Subnormal x, tiny normal x with small y, very small normal x and y | 196,608 | 133,800 | 0 |

These are value comparisons with exceptions masked. No Excel chain
needs this range. The AMD product still rounds as before.

## Intel special operands (2026-12-27)

With exceptions masked, check the explicit integer bit before normalizing
the significand. If the exponent is nonzero and the bit is clear, return
the indefinite value. For two NaNs, prefer a quiet NaN, then the greater
payload, then the positive sign. Set the quiet bit on the selected value.
FSINCOS returns the same NaN twice. FYL2XP1 with an infinite operand
uses the sign of the product, except for negative infinite x or a zero
other operand, which give the indefinite value.

For each instruction the fresh sets use SplitMix64 seed `0x8c02` and
65,536 inputs per set on INTEL-6-60. For binary operations the special
value appears in x, y or both. Count a row if RN, RD or RU differs.

| Inputs | Instructions | Rows | Before | After |
|---|---|---:|---:|---:|
| Signed NaNs with random payloads | All eight | 524,288 | 524,288 | 0 |
| Nonzero exponent with clear integer bit | All eight | 524,288 | 491,555 | 0 |
| Signed infinity and small finite operands or another infinity | FYL2XP1 | 65,536 | 40,996 | 0 |

In the final atlas canary 0 of 388,632 modelled comparisons differed
across the eight instructions, including 0 of 35,352 modelled special
cases. This supersedes the earlier FSINCOS count of 11 differences per
control word. The shared range guard leaves 8,892 comparisons unscored
in partially covered sets. It also excludes all 4,096 wide FPTAN inputs.
A separate replay of the unscored `canary --rows` output through the Intel
functions gave 0 differences on 84 F2XM1, 4,192 FPTAN and 8,712 FYL2XP1
comparisons. Together these cover the 401,620 comparisons. Some inputs
are outside the documented domains. These are value checks, including
both FSINCOS results and whether it pushes. They do not check flags.

## Processor batch on 2026-12-27

Replayed [questions.tsv](../../tools/intel-batch/questions.tsv) through
`calc_func::invoke` on INTEL-6-60 with each processor setting. Inputs
include the two LOGEST columns as arrays, comparing the first result.
The Intel column records DNA Calc on Intel. The AMD column records Excel
on AMD. There is no new Excel capture.

| Comparison | Rows | Differences at 24077806cf | At b7ae36993 |
|---|---:|---:|---:|
| Intel model against Intel | 222 | 1 | 0 |
| Default hardware against Intel | 222 | 0 | 0 |
| AMD model against AMD | 222 | 0 | 0 |
| Ordinary rows against Intel, each setting | 336 | 0 | 0 |

Row 87 has EXP input `bfcbd6dbaf60d52a`. The Intel model now returns
`3fe9beba0a17700f`. The AMD model retains `3fe9beba0a17700e`.

## Combined Intel checks on 2026-12-27

Replaying the captures of seed 20261227 on INTEL-6-60 produced files
identical to those from INTEL-6-207. The eight captures each have
200,000 inputs. Compare all of RN, RD and RU, and both FSINCOS values.
These are regression checks. The independent samples for each change
are recorded in that instruction's section.

A final independent run used the same distributions, seed `0x27e185b`,
and 1,048,576 new inputs per instruction. Counts below are rows with a
difference. Each pair compares 24077806cf with b7ae36993.

| Instruction | Capture before | Capture after | Fresh before | Fresh after |
|---|---:|---:|---:|---:|
| F2XM1 | 798 | 0 | 4,135 | 0 |
| FPTAN | 0 | 0 | 12 | 0 |
| FPATAN | 6 | 0 | 25 | 0 |
| FYL2X | 0 | 0 | 0 | 0 |
| FSIN | 99,026 | 0 | 519,305 | 0 |
| FCOS | 97,030 | 0 | 509,264 | 0 |
| FSINCOS | 104,723 | 0 | 549,122 | 0 |
| FYL2XP1 | 42,196 | 0 | 221,503 | 0 |
| All eight | 343,779 | 0 | 1,803,366 | 0 |

For FSIN, FCOS and FSINCOS the baseline includes the 320-bit reduction
described [above](#intel-fsincos-dc-gj1cr8) for magnitudes from 1.
For FYL2XP1 it is the earlier reference series.

At the same two commits the atlas input and hardware digests agreed
on the [nine call shapes](#intel-call-shapes-on-2026-12-27) and on all
the `deep` walks. On INTEL-6-60 the map went from 938 differences to 0
in 28,311,552 comparisons. The walks went from 578 differences to 0 in
4,194,304 comparisons to nearest (567 F2XM1 and 11 FPATAN before).

The separate `x87_cpu` fixture includes COS input `4062a6de023b2c9c`.
The software Intel build gives `bf86a175abef3a93` through FPTAN, the
recorded Intel result. The test selector now uses that measurement.
The reference and AMD values remain `bf86a175abef3a94`.

## AMD coefficient bounds on 2026-12-28

On dna-firehorse (AMD-23-1, stepping 2), choose an operand only when
moving a coefficient to an adjacent magnitude changes a final result.
The [search](HARNESS.md#directed-search) compares all four rounding
modes. Count the question once if any mode differs. These are the
`directed` lines with `--model amd --seed 28121 --draws 0`, selecting
each instruction and path separately. F2XM1 includes the [P change](#amd-f2xm1-inner-sums-2026-12-28).
Indices are zero-based in the stored arrays.

| Instruction | Path | Coefficients | Focus attempts | Differing / selected |
|---|---|---|---:|---:|
| F2XM1 | rational | P[0–3], Q[0–3] | 300,000 | 0 / 31,846 |
| FYL2X | near | linear, P[0–3], Q[0–4] | 3,000,000 | 0 / 41,917 |
| FYL2X | exponent | linear, P[0–3], Q[0–4] | 3,000,000 | 0 / 21,734 |
| FPTAN | direct | shared constant, P[0–3], Q[0–3] | 300,000 | 0 / 29,154 |
| FPTAN | reciprocal | shared constant, P[0–3], Q[0–3] | 300,000 | 0 / 21,374 |
| FPATAN | direct | P[0–7], Q[0–7] | 200,000 | 0 / 5,169 |
| FPATAN | quadrant | P[0–7], Q[0–7] | 200,000 | 0 / 2,938 |

For every coefficient in every row both one-step faults were found
in software with `--phase controls` (28121, limit 3,000,000 and
28128, limit 8,000,000). The FYL2X linear factor uses the 68-bit
grid of the multiplication. Its witnesses also distinguish the
neighbours at the source constant's 67 bits.
On hardware the remaining offsets in magnitude were [0, 0] for
each coefficient, holding the other coefficients and rounding rules
fixed. The `witness` lines give the two operands and modes, which
can coincide. A separate copy with changed literals reproduced the
156 exclusions.

The search tests only neighbours of the shared FPTAN constant C.
Moving C can increase **both** magnitudes in the division. To check
the wider interval of ±2⁵⁰ steps separately, split it in two until
a whole interval can be rejected or one value remains. For [a,b],
use a in P and b in Q, then b in P and a in Q. These two rounded
answers enclose all joint moves in [a,b] since each polynomial is
positive and grows with its own constant. Discard an interval if
the hardware answer lies outside. Test surviving points on the
next operands. Each path independently leaves the current C.

| Path | x | Mode | Hardware | Remaining values |
|---|---|---|---|---:|
| direct | `3ffec7d4e33f3b58cb8e` | RN | `3ffefd8d135200ddb398` | 41 |
| direct | `3ffec3ad886b020af470` | RD | `3ffef573bff90cdae39a` | 1 |
| reciprocal | `3ffec99c47a20dc6ef36` | RD | `3fff808cba3fcfe35f04` | 79 |
| reciprocal | `3ffed0b7cd8d65d02c9a` | RD | `3fff87e4fdfdde645e61` | 5 |
| reciprocal | `3ffecf298e310541569e` | RD | `3fff8640228e44d1b057` | 1 |

## Review of the AMD models (2026-12-28)

The review wrote the four AMD paths again from the formulas and chose
98,982 operands with a search of its own, each asked in all four rounding
modes. The operators of dna-firehorse (AMD family 23, model 1) and kode-fi
(family 23, model 49) ran the questions there and report 0 differences from
the model on the 395,928 lines, by the digest of the answers. Before the
change of P[3] the model gives another answer on 736 of the 72,828 F2XM1 lines.

| Instruction | Operands | Aimed at inner roundings |
|---|---:|---|
| F2XM1 | 18,207 | both signs |
| FYL2X | 26,345 | near one, other exponents |
| FPATAN | 25,270 | direct and all quadrants |
| FPTAN | 29,160 | direct, reciprocal, arguments that need reduction |

The witnesses above vary one coefficient at a time. Alone they leave
thousands of joint changes of coefficients possible for FYL2X, FPATAN
and FPTAN. With these questions none of those tried is left, 55,000 to
4,300,000 for each path. Exact ties in most inner products never appeared.

A further 30,642 operands, 30,000 of them random, were answered by
AMD-23-1 after the repair was finished: 0 differ from the model.

No operand is known where these four models differ from an AMD processor.
Families 25 and 26 have only been asked random operands. Exception flags
remain with dc-r8tc9.

On INTEL-6-207 the new focused search of `small-quadrant` and
`table-quadrant` (seeds 40712 and 40711) found 0 differences in 327
coefficient questions. In `table-quadrant` the last coefficient stayed
open on one side.
