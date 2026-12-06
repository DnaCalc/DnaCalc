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
| `X87.CTRL.INTEL-6-60.RC-honoured` | All eight transcendentals honour rounding control: RD <= RN <= RU on 20,000 of 20,000 each; RZ equals RD for a positive result and RU for a negative one on every row; the RD and RU results are one unit apart (F2XM1: equal on 36 rows, FPATAN on 199, FSIN 6, FSINCOS 3, FCOS 6) | measured | same table. FCOS's 4,217 rows counted under `_2plus` are 1 - 2^-64 against 1.0, one unit across a binade |
| `X87.FPTAN.INTEL-6-60.RC-tiny` | For an operand below 2^-32 in magnitude, FPTAN under RN returns the operand (845 of 845 rows with exponent -40..-33), and in the direction toward zero it returns one unit less than the operand on 733 of those 845, although tan x > x. None of the 3,251 rows with exponent -32..-1 does that | measured | canary rows `FPTAN.random.{133f,173f,1b3f}`; Intel's bound for the directed modes is 1.5 ulp (SDM v1 §8.3.10) |
| `X87.CONST.INTEL-6-60.RC` | FLDPI, FLDL2E, FLDLG2 and FLDLN2 are one unit lower under RD and RZ than under RN and RU; FLDL2T is one unit higher under RU than under the other three; precision control changes none; FLD1 and FLDZ never change | measured | settle.txt, constants table (42 values); matches "an internal 66-bit constant is rounded" (SDM v2, APM v5) |

## Status word

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `X87.FLAG.INTEL-6-60.C1-exact-ops` | For FADD, FMUL, FDIV and FSQRT, C1 is set exactly when the result is one unit above the truncated exact value: 20,000 of 20,000 each | measured | settle.txt, second table |
| `X87.FLAG.INTEL-6-60.C1-internal` | For the transcendentals C1 reports the last rounding of the instruction's internal value: it is set on rows whose result equals the truncated exact value (F2XM1 1,979, FYL2X 1,260, FPATAN 487, FPTAN 4,057, FYL2XP1 1,889 of 20,000) and clear on rows one unit above it (13, 0, 22, 327, 143) | measured | same table; the exact value is the software x87's |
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
| `X87.F2XM1.INTEL-6-60.RANGE-outside` | For a magnitude above 1 (11 operands from 1 + 2^-63 to 2^63) F2XM1 returns the operand with PE set; F2XM1(1) = 1 and F2XM1(-1) = -0.5 | measured | settle.txt, ranges table; "undefined" in both manuals |
| `X87.FYL2XP1.INTEL-6-60.RANGE-outside` | Beyond the bound FYL2XP1 still returns log2(1 + x) at 0.3, 0.5, 1, 3, -0.3, -0.5 (to the digits printed); at -1 and -2 it returns the operand | measured | same; the vendors document different bounds (INVENTORY.md) |
| `X87.FPTAN.INTEL-6-60.RANGE-2p63` | At 2^63 FPTAN, FSIN, FCOS and FSINCOS set C2 and leave the operand; FPTAN and FSINCOS return the real indefinite as the first result; just below 2^63 they compute | measured | same |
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

Rows on which the software x87 (the exact value rounded once) returns the hardware's first result,
under 133f, from canary.tsv. This is the measured state of the backends `Soft`, `Soft-AMD` and, for
every instruction but FYL2X, `Soft-Intel` (dc-gj1cr.9). The Intel model of FYL2X follows the table.

| Id | Set | Equal of rows |
|---|---|---|
| `X87.SOFT.INTEL-6-60.VALUE-exact-ops` | FADD, FSUB, FSUBR, FMUL, FDIV, FDIVR, FSQRT, FRNDINT, FSCALE, FABS, FCHS `random` | 4,096 of 4,096 each |
| `X87.SOFT.INTEL-6-60.VALUE-memory-forms` | The 24 memory and integer forms of the arithmetic, `random`; FILD m16, m32, m64 and FBLD, `random` | 4,096 of 4,096 each |
| `X87.SOFT.INTEL-6-60.VALUE-loads` | FLD m32, FLD m64 over every bit pattern (a NaN operand is not modelled by the runner) | 4,076 of 4,076; 4,091 of 4,091 |
| `X87.SOFT.INTEL-6-60.VALUE-f2xm1` | `random`; `walk` | 3,674 of 4,096; 3,752 of 4,096 |
| `X87.SOFT.INTEL-6-60.VALUE-fyl2x` | `random`; `walk`; `chain-ln`; `chain-log10` | 3,850; 3,762; 3,848; 3,846 of 4,096 |
| `X87.SOFT.INTEL-6-60.VALUE-fpatan` | `random`; `walk`; `chain-atan`; `chain-atan-reduced` | 3,993; 4,015; 4,091; 3,819 of 4,096 |
| `X87.SOFT.INTEL-6-60.VALUE-fptan` | `random`; `walk` | 3,883; 3,943 of 4,096 |
| `X87.SOFT.INTEL-6-60.VALUE-fyl2xp1` | `random`; `walk` (3,072 rows inside the software's range) | 3,654 of 4,096; 2,795 of 3,072 |
| `X87.SOFT.INTEL-6-60.VALUE-special` | `special` sets: FADD, FMUL, FDIV, FSCALE, FYL2X, FPATAN of 2,209; FSQRT, FRNDINT of 47 | 1,341; 1,265; 1,277; 1,265; 1,352; 1,260; 36; 37 |
| `X87.SOFT.INTEL-6-60.PC-transcendentals` | The software x87 rounds the transcendentals to the precision-control width; the hardware does not: under 123f it equals the hardware on 8 (F2XM1), 9 (FYL2X), 18 (FPATAN), 8 (FPTAN), 4 (FYL2XP1) of 20,000 | contradicted model, fixed for the vendor backends in dc-gj1cr.9 |

## The Intel model of FYL2X

`Soft-Intel` and `Hybrid-Intel` answer FYL2X as log2(x) cut toward zero to 67 bits, times y
exactly, rounded once under the rounding control (calc-func `soft87::intel::ext_fyl2x`; the form
lane fsp1 fitted to probe results, dc-as2q1).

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
