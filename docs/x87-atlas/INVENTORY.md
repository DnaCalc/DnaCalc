# The x87 atlas: inventory of the complete set

Part 1 of the atlas (dc-gj1cr.1). It lists every x87 instruction that computes a value, what the
Intel and AMD manuals pin for each, and the behaviour around the values: control word, status
word, special operands. [PLAN.md](PLAN.md) says how each group is probed and in what order;
[CLAIMS.md](CLAIMS.md) holds what has been measured.

## Sources

Read on 2026-12-06 from the vendors' public PDFs (a search agent quoted them; the section numbers
below are from these editions and move between editions):

- Intel 64 and IA-32 Architectures Software Developer's Manual: vol. 1 253665-093US, vol. 2
  325383-093US, vol. 3 325384-093US (September 2026). Cited as SDM v1, v2, v3.
- AMD64 Architecture Programmer's Manual: vol. 1 24592 rev 3.25 (May 2026); vol. 5 26569 rev 3.16
  as contained in the combined public manual 40332 rev 4.11 (October 2026). Cited as APM v1, v5.
  The standalone vol. 5 PDF on AMD's portal is marked confidential and was not used.

No erratum about transcendental results was found in nine revision guides and specification
updates sampled (not exhaustive). The manuals say nothing about one vendor's results against the
other's. The only statement about variation is SDM v3 §25.18.8: P6 and Pentium results "may differ
from the Intel486 processors by about 2 or 3 ulps", and C1 with them.

## The instructions

"Pinned" means the manuals and IEEE 754 fix every bit of the result for every operand and control
word. Forms are listed because a memory or integer form converts its operand first, which has its
own flags.

### A. Exactly specified arithmetic (pinned; precision and rounding control apply)

| Instruction | Forms |
|---|---|
| FADD, FSUB, FSUBR, FMUL, FDIV, FDIVR | `ST(0),ST(i)`; `ST(i),ST(0)`; the popping `FxxxP ST(i),ST(0)`; `m32fp`; `m64fp`; integer `FIxxx m16int`, `m32int` (7 forms each, 42 in all) |
| FSQRT | `ST(0)` |

One correctly rounded result at the precision the PC field selects (24, 53 or 64 bits), in the
direction the RC field selects. The exponent range stays the extended one under every PC, which is
what makes x87 "double" differ from binary64 near overflow and underflow.

### B. Exactly specified, x87-specific (pinned, with documented implementation freedom marked)

| Instruction | Forms | What is left open by the manuals |
|---|---|---|
| FPREM, FPREM1 | `ST(0), ST(1)` | With an exponent difference of 64 or more the reduction is partial and C2 is set. Intel: the number of quotient bits reduced is "an implementation-dependent number between 32 and 63" (SDM v2). AMD fixes it: `N = 32 + (ExpDiff mod 32)` (APM v5). A documented place where the vendors may differ |
| FRNDINT | `ST(0)` | nothing (RC applies, PC does not) |
| FSCALE | `ST(0), ST(1)` | nothing; neither manual limits the scale |
| FXTRACT | `ST(0)` to two results | nothing; zero gives -infinity and a zero, with ZE |
| FABS, FCHS | `ST(0)` | nothing; sign-bit operations, valid on every encoding |
| FLD | `m32fp`, `m64fp`, `m80fp`, `ST(i)` | nothing; `m80fp` raises no exception, the narrower forms raise DE and IE (SNaN) |
| FILD | `m16int`, `m32int`, `m64int` | nothing (exact) |
| FBLD | `m80bcd` | invalid BCD digits: undefined on both vendors |
| FST, FSTP | `m32fp`, `m64fp`; FSTP `m80fp`, `ST(i)` | nothing (RC applies) |
| FIST, FISTP | `m16int`, `m32int`; FISTP `m64int` | nothing; overflow stores the integer indefinite with IE |
| FISTTP | `m16int`, `m32int`, `m64int` (SSE3) | Intel's page does not state the stored value on overflow; AMD's does (APM v1 table 6-21) |
| FBSTP | `m80bcd` | nothing; overflow stores the packed BCD indefinite |
| FCOM, FCOMP, FCOMPP, FUCOM, FUCOMP, FUCOMPP, FICOM, FICOMP, FCOMI, FCOMIP, FUCOMI, FUCOMIP, FTST, FXAM | register and memory forms | flags only; nothing open |
| FXCH, FCMOVcc | register | bit copies; in the atlas only as controls |

### C. Constants (pinned to a 66-bit internal value rounded by RC)

FLD1, FLDZ, FLDPI, FLDL2E, FLDL2T, FLDLG2, FLDLN2. SDM v1 §8.3.4 and the FLD1 page in v2: "an
internal 66-bit constant is rounded (as specified by the RC field in the FPU control word)"; PE is
not raised and C1 is not set by that rounding. APM v5 says the same. Seven instructions, four
rounding modes: 28 values per host, a complete set.

### D. The four DNA Calc reaches (not pinned)

| Instruction | Operands | Documented range | Documented accuracy |
|---|---|---|---|
| F2XM1 | `ST(0)` | -1.0 to +1.0; outside it "the result is undefined" (both vendors) | see below |
| FYL2X | `ST(1) = y`, `ST(0) = x` | x > 0 | Intel: within 1 ulp only for y = 1, otherwise within 1.35 ulp under RN |
| FPATAN | `ST(1) = y`, `ST(0) = x` | all | see below |
| FPTAN | `ST(0)`, pushes 1.0 | magnitude below 2^63; outside it C2 is set and the operand stays | Intel: the bound holds for reduced arguments only |

### E. The other transcendentals (not pinned)

| Instruction | Operands | Documented range |
|---|---|---|
| FYL2XP1 | `ST(1) = y`, `ST(0) = x` | Intel: magnitude of x below 1 - sqrt(2)/2, undefined outside. AMD contradicts itself: v5 gives sqrt(1/2) - 1 to sqrt(2) - 1, v1 §6.4.5 gives 0 < magnitude < 1 - sqrt(2)/2 |
| FSIN, FCOS | `ST(0)` | magnitude below 2^63 |
| FSINCOS | `ST(0)` to two results | magnitude below 2^63 |

Accuracy, for D and E. Intel, SDM v1 §8.3.10: "the worst case error on transcendental functions is
less than 1 ulp when rounding to the nearest (even) and less than 1.5 ulps when rounding in other
modes", and the functions "are guaranteed to be monotonic". AMD, APM v1 §6.4.5.1: "accurate to
within one unit in the last place"; no monotonicity statement, no bound for the directed modes.
Intel reduces the trigonometric operands with a 66-bit pi (SDM v1 §8.3.8, `f = C90FDAA2 2168C234
C`) and warns that it "is not always sufficiently accurate"; AMD is silent on its pi.

So for D and E the manuals leave the last bit open on both vendors, and that is where the vendors
differ (dc-as2q1: 0.2% to 11% of random operands, always by one unit of the 64-bit significand).

### Not value-computing

FINIT, FCLEX, FLDCW, FSTCW, FSTSW, FSTENV, FLDENV, FSAVE, FRSTOR, FXSAVE, FXRSTOR, FINCSTP,
FDECSTP, FFREE, FNOP, FWAIT. They set or read the environment that the probes vary; they are not
subjects.

## Around the values

### Control word

| Field | Manuals | Measured on INTEL-6-60 (this round) |
|---|---|---|
| Precision control | Affects only the add, subtract, multiply, divide and square-root families (SDM v1 §8.1.5.2; APM v1 §6.2.3.2). Everything else is excluded by omission | The eight transcendentals, FSCALE and FRNDINT return the same bits under PC 53 and PC 24 as under PC 64: 0 of 20,000 differ for each. FADD, FDIV and FSQRT honour it |
| Rounding control | "Controls how the results of x87 FPU floating-point instructions are rounded" (SDM v1 §8.1.5.3). Neither vendor says outright that the transcendentals honour it; Intel implies it by giving a separate bound for "other modes". FPREM and FPREM1: no effect | All eight transcendentals honour it: RD <= RN <= RU on 20,000 of 20,000 operands each, the RD and RU results are at most one unit apart, and RZ is RD for a positive result and RU for a negative one |
| Exception masks | Masked responses are fully specified | The probes keep all six masked (an unmasked exception would trap) |
| Infinity control (bit 12) | Ignored since the 387 | Excel's 133f has it set; the probes keep it |

### Status word

| Flag | Manuals | Measured on INTEL-6-60 |
|---|---|---|
| PE | Set when the result is inexact | Set on 20,000 of 20,000 random operands of F2XM1, FYL2X, FPATAN, FPTAN and FYL2XP1; clear on exact results such as FYL2X(0, 1) and FPATAN(0, 0) |
| C1 | "Set if result was rounded up; cleared otherwise" on every arithmetic and transcendental page (SDM v2); AMD: rounded up or down "if a precision exception was detected" (APM v5). Only AMD says which FSINCOS result it describes (ST(1)) | Exact for FADD, FMUL, FDIV, FSQRT (20,000 of 20,000 each). For the transcendentals C1 is the direction of the instruction's own last rounding of its internal value: it is set on rows whose result equals the truncated exact value (F2XM1 1,979, FYL2X 1,260, FPATAN 487, FPTAN 4,057, FYL2XP1 1,889 of 20,000) |
| DE | Raised by the arithmetic families, FSQRT, FPREM, FPREM1, FSCALE, FRNDINT, FXTRACT, compares, FTST, FLD of a narrow denormal, and all eight transcendentals; not by the stores, FILD, FBLD, FABS, FCHS, FXAM, the constants | Set by all eight transcendentals and the arithmetic on a denormal operand |
| UE, OE, ZE, IE | Specified | UE and PE on a denormal result of F2XM1, FPTAN, FSIN, FSINCOS, FYL2XP1; ZE from FYL2X at x = 0 and FXTRACT of 0 |
| C2 | Incomplete reduction (FPREM, FPREM1) or operand out of range (FSIN, FCOS, FSINCOS, FPTAN); out of range, ST(0) is left unchanged and FPTAN and FSINCOS push nothing (SDM v2, their operation sections) | Set at 2^63 with the operand unchanged in ST(0). FPTAN and FSINCOS push nothing: one value on the stack, the operand (TOP in the status word, AMD-23-1, `hosts/dna-firehorse/settle.txt`). The first runner always stored two registers and so read an empty one, which it reported as "the real indefinite in the first result": a stack underflow of the runner, not the processor's result (corrected in dc-gj1cr.11; the INTEL-6-60 file is rerun under dc-gj1cr.3) |
| C0, C3 and C1 after FPREM | The low three quotient bits | Recorded in the status word of every row |

A condition code that the manuals leave undefined for an instruction is recorded as the
instruction left it from a status word of zero (the runner starts every execution with FNINIT).
`FNCLEX` does not clear C0 to C3: the first probe run showed FXAM's codes in the next instructions'
rows until the runner was changed.

### Special operands

| Operand | Manuals | Measured on INTEL-6-60 |
|---|---|---|
| Unnormal, pseudo-infinity, pseudo-NaN (integer bit 0, exponent not 0), including the zero significand "pseudo-zero" | Unsupported: IE and the real indefinite (SDM v1 §8.2.2, table 8-3 and 8-10; APM v1 §6.3.4.2, table 6-9) | 108 rows over 19 instructions: IE on 104, with the real indefinite (FSTP m64 stores the binary64 default NaN, FISTP m32 the integer indefinite); the other 4 are FXAM, which raises nothing and classifies them as unsupported (C3 C2 C0 = 000) |
| Pseudo-denormal (exponent 0, integer bit 1) | Treated as a denormal with exponent 1, DE raised (both) | As documented |
| Denormal | DE | As documented |
| Signalling NaN | IE, the quieted NaN returned | As documented |
| Two NaNs | The larger significand; an SNaN with a QNaN gives the QNaN; two SNaNs the larger, quieted (SDM v1 §4.8.3.5, table 4-8; APM v1 table 6-7). AMD adds: equal significands with different signs give an undefined result. Intel is silent on that case | As documented; with equal significands and different signs the positive NaN comes out, in either operand order, on all eight two-operand instructions probed |
| Real indefinite | `ffff c000 0000 0000 0000` (both) | As documented |
| Signed zeros and infinities | Specified per instruction (the result tables in SDM v2) | Rows in `hosts/dna-koderbot/settle.txt` |

### Outside the documented ranges (measured on INTEL-6-60; "undefined" in the manuals)

- F2XM1 with a magnitude above 1 returns its operand unchanged with PE set (10 operands from 1 +
  2^-63 to 2^63); -1 gives -0.5 and +1 gives 1.
- FYL2XP1 beyond its bound still returns y log2(1 + x) for the operands probed with 1 + x > 0 (0.3,
  0.5, 1, 3, -0.3, -0.5); -1 and -2 return the operand.
- FSIN of FLDPI is exactly -2^-64 and FPTAN of FLDPI/2 is exactly -2^65: the 66-bit pi, as
  documented.

These are single-host facts until the AMD hosts run the same probe.
