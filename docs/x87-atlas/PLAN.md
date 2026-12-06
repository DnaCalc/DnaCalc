# The x87 atlas: plan for the complete set

Part 1 of the atlas (dc-gj1cr.1), with [INVENTORY.md](INVENTORY.md) (what exists and what the
manuals pin) and [CLAIMS.md](CLAIMS.md) (what has been measured). The probe runner and the recipe
form are in [HARNESS.md](HARNESS.md).

## 1. What the plan decides

1. **Three depths.** Every value-computing instruction gets the light longitudinal set on every
   host. The exactly specified groups (A, B, C of the inventory) stay there unless a digest differs
   between hosts. The four DNA Calc reaches (F2XM1, FYL2X, FPATAN, FPTAN) go deep now; FYL2XP1,
   FSIN, FCOS and FSINCOS go deep after them.
2. **A host class is what CPUID shows**, written `INTEL-6-60` (vendor, family, model). Four of the
   five hosts are virtual machines whose CPUID is the hypervisor's model, so a class is a label for
   a set of hosts that return the same bits, never a statement about silicon. Two classes are
   merged only by equal digests over the whole longitudinal set and every deep set.
3. **Three control words in every deep probe.** The transcendentals honour rounding control
   (measured, CLAIMS.md), so one operand run under round-down, round-up and round-to-nearest gives
   the floor and the ceiling of the instruction's internal value on the 64-bit grid and which half
   it lies in. C1 under RN repeats which of RD and RU RN chose: a consistency check on the three
   results, not a fourth constraint. That is three constraints per operand where one result gives
   one, from the documented interface alone. Precision control is not an axis for them: they
   ignore it (measured). Intel bounds the directed modes (SDM v1 §8.3.10); AMD gives no bound or
   monotonicity for them (APM v1 §6.4.5.1), so the interval reading holds for a class only once
   `settle` shows RD <= RN <= RU, RU - RD <= 1 unit and C1 = (RN != RZ) on that class (AMD-23-1:
   20,000 of 20,000 rows per instruction, settle after dc-gj1cr.11). A class that fails it is fitted
   on RN alone (error curves and ties). A row with RD = RU (F2XM1 36, FPATAN 199 of 20,000 on
   INTEL-6-60; FPATAN 25 on AMD-23-1) has its internal value on the 64-bit grid: its interval is a
   point, an equality constraint.
4. **Shape first, on intervals.** A model is fitted to the intervals of item 3, never to a match
   rate. The first question per instruction and class is whether "the exact value plus a smooth
   error, rounded once" explains a walk of consecutive operands: each row bounds the error to an
   interval, and the intervals of a walk either intersect (a smooth error, located to about
   1/4096 of a unit by a 4,096-step walk) or do not (the internal rounding sequence shows). How far
   they miss is measured by the slack, the largest lower end minus the smallest upper end
   (`deep.tsv`, `err_lo`, `err_hi`, `window`). The number of rows that must be dropped (`drop`) is a
   diagnostic only: it counts operands whose exact value lies near the grid, not the size of the
   error.
5. **A model is labelled by rows, per class and per set**: rows equal of rows run. It is never
   called exact before a frozen holdout drawn after the model was frozen shows zero differing rows.
6. **Software state today** (CLAIMS.md, `X87.SOFT.*`): the software x87 rounds the exact value
   once. On INTEL-6-60 that equals the hardware on 89.7% to 97.5% of random in-range operands of
   the four, and it differs in kind outside the values (it honours precision control where the
   hardware ignores it, flushes extended denormal results to zero, reads unnormals by value,
   returns the indefinite for a quiet NaN operand, and models no flags).

## 2. Claims and evidence

A claim id is `X87.<SUBJECT>.<CLASS>.<KIND>-<slug>`:

- **Subject**: an instruction (`F2XM1`) or a topic that spans instructions (`CTRL`, `FLAG`,
  `SPECIAL`, `NAN`, `CONST`, `SOFT`).
- **Class**: `INTEL-6-60`, `AMD-23-1`, `AMD-23-49`, `AMD-23-96`, `INTEL-6-79`; `DOC-INTEL` and
  `DOC-AMD` for a statement of a manual; `ALL` once every probed class agrees (the claim lists
  them).
- **Kind**: `PC`, `RC` (control word), `C1`, `PE`, `DE` (flags), `ENC` (encodings), `SELECT` (NaN
  selection), `RANGE` (outside the documented range), `VALUE` (the bits of results: rates, shapes,
  models), `DIFF` (a difference between two classes), `EDGE` (a located boundary).
- **Status**: `measured` (a probe on that class shows it), `documented` (a manual says it, not
  yet measured on the class), `inferred`, `open`, `contradicted`.

Evidence per claim: the set or recipe name, the host fingerprint (CPUID leaf 1, brand string,
hypervisor, microcode revision as the operating system reports it, the runner's set version), the
argument digest and the answer digest, and for a difference the rows themselves. Values are 20 hex
digits (sign and exponent, then the significand), control and status words 4. Rows of a differing
chunk are small and are committed under `docs/x87-atlas/hosts/<host>/`; a deep run's full rows go
to R2 (`dnacalc-evidence`, prefix `research/x87-atlas/<YYYYMMDD>-<host>/`, to be confirmed by the
coordinator) and are cited by prefix, files and bytes.

## 3. Probe recipes per group

A recipe is an index-addressed set of (instruction, control word, operands), as in the smart
fuzzer; HARNESS.md gives the form. The sets of version `x87-canary/2` are built in the runner today.

| Group | Sets | Operands | Control words |
|---|---|---|---|
| A arithmetic | `random` 4,096; `special` 47 x 47 | random 64-bit significands, exponents -40..40; every pair of the 47 special and edge encodings | RN, RD, RU, RZ at PC 64; RN at PC 53 and PC 24 |
| A, memory and integer forms | `random` 4,096; `special` | a random extended ST(0) against a binary32 or binary64 with exponent -30..30, or any int16 or int32; seven special ST(0) values against 17 special narrow operands (zeros, denormals, infinities, signalling and quiet NaNs) or 6 special integers | as above |
| B x87-specific | `random` 4,096; `special` | per instruction: FPREM and FPREM1 with exponent differences 0..70 (the partial case above 63); FSCALE scales to 2^13; FRNDINT and the integer stores up to their overflow; FSTP m64 and m32 across their denormal and overflow ranges; FBSTP to 2^62 | as above |
| B, loads | `random` 4,096; `special` | FLD m32 and m64 over every bit pattern; FILD m16, m32, m64; FBLD over valid packed BCD, with three invalid-digit encodings and one with non-zero ignored bits 72..78 in its special set (undefined in both manuals) | as above |
| C constants | `const` 1 | none | all six: 42 rows, complete |
| D the four | `random` 4,096; `walk` 4 x 1,024 consecutive significands; `chain-*` 4,096 per call shape of calc-func; `special` | section 5 | random and special under all six; walk and chain under RN (deep sets add RD and RU) |
| E the rest | `random` 4,096; `walk`; `wide` 4,096 up to 2^62; `special` | reduced operands below 1; the wide set shows the argument reduction | as D |
| Around the values | `settle` (the runner's command) | NaN pairs, encodings, operands outside the ranges, DE, repeatability | RN |

Rules carried from the smart fuzzer: counter-based draws (a value depends only on batch, axis,
seed and index), exact arithmetic only in recipes, a set is never edited in place (a change is a
new version name, so a digest always means one input set), and a second run on the same host must
give the same digests (it does: 0 of 66,000 repeated executions differed, and two canary runs were
byte-identical).

## 4. The light longitudinal set

`x87-canary/2`, built today: 74 instructions and forms, 862 digest lines (instruction, set, control
word), 1,942,114 rows, 14.4 s of one core on dna-koderbot. (Version 1 was the 40 register forms:
454 lines, 1,067,500 rows, 7.8 s; its lines keep their digests in version 2.)

| Per instruction | Rows |
|---|---|
| Arithmetic, FSCALE, FPREM, FPREM1, FCOM, FUCOM, FCOMI, FUCOMI (two operands) | 4,096 x 6 control words + 2,209 x 6 = 37,830 |
| Arithmetic with a binary32 or binary64 operand (12 forms) | 4,096 x 6 + 119 x 6 = 25,290 |
| Arithmetic with an int16 or int32 operand (12 forms) | 4,096 x 6 + 42 x 6 = 24,828 |
| FLD m32, m64; FILD m16, m32, m64; FBLD | 4,096 x 6 + 17 x 6 = 24,678; + 6 x 6 = 24,612; + 9 x 6 = 24,630 |
| One-operand instructions and stores | 4,096 x 6 + 47 x 6 = 24,858 |
| Constants | 6 |
| F2XM1 | 24,858 + 4,096 walk = 28,954 |
| FYL2X, FPATAN | 37,830 + 4,096 walk + 2 x 4,096 chain = 50,118 |
| FYL2XP1 | 37,830 + 4,096 walk = 41,926 |
| FPTAN, FSIN, FCOS, FSINCOS | 24,858 + 4,096 walk + 4,096 wide = 33,050 |

What is kept: per host, `docs/x87-atlas/hosts/<host>/canary.tsv` (fingerprint, then one line per
(instruction, set, control word): rows, argument digest, answer digest of the hardware, and the
rows on which the software x87 equals it) and `settle.txt`. No result rows are kept for equal
digests.

When it runs:

1. Once on each of the five hosts (dc-gj1cr.3). The cross-host table is 862 lines by 5 hosts:
   equal or different. Every "different" line outside groups D and E is a finding and gets its
   rows listed.
2. Again on a host when its fingerprint changes: the keeper compares CPUID leaf 1 and the
   microcode revision with the header of the committed `canary.tsv` at the start of its nightly
   run and reruns on a change. A changed digest files one P2 bead with the differing rows.
3. Again on every host when the set version changes or a host is added.
4. Otherwise monthly, with the keepers' full bank replay: 15 s per host.

Version `x87-canary/3` (dc-r5jsp) adds RD and RU on the walk and chain sets: 886 lines, the 862 of
version 2 with the same digests. Version `x87-canary/4` (dc-gj1cr.11) has the same sets and
argument digests and records FPTAN and FSINCOS with C2 set as the one value they leave; earlier
files hold the first runner's stack underflow on those rows. dna-firehorse has version 4, dna-koderbot
version 3, the other three hosts version 2; each reruns under dc-gj1cr.3.

## 5. The deep plan for the four

### 5.1 What Excel's chains feed them

calc-func has ten call sites of the four (`grep -rn 'F::fyl2x(\|F::f2xm1(\|F::fpatan(\|F::tan('
crates/calc-func/src` prints 14 lines, in `ported/excel_numeric/mod.rs` and `x87_chains.rs`: the
ten and the four forwarders of `Counting<F>`). Every
one runs under control word 133f. The operand shapes follow from the code and are pinned by the
test `the_four_are_fed_only_these_operand_shapes` (dc-gj1cr.9):

| Instruction | Call site | ST(1) | ST(0) |
|---|---|---|---|
| FYL2X | `log_with` (LN, LOG10 and 17 internal logarithms of the beta, gamma and deviance chains) | FLDLN2 or FLDLG2 | a positive finite binary64 other than 1, loaded: 53-bit significand, exponent -1074..1023 |
| FYL2X | `pow_direct` (the direct power) | the exponent, a binary64 | the base, a positive binary64 |
| F2XM1 | `pow2_excel_exp` (EXP and every `exp_ext`), two sites | | the fraction left by FRNDINT, negated when negative: 0 <= f <= 0.5, 64-bit significand |
| F2XM1 | `pow2_positive` (through `pow2`, the direct power) | | the fraction, either sign: magnitude <= 0.5, 64-bit significand |
| FPATAN | `atan_with` | x, a binary64 | 1.0 |
| FPATAN | `atan_reduced_with` (magnitude above 1) | 1.0 | the magnitude, a binary64 above 1 |
| FPATAN | `atan2_with` | the 80-bit quotient y / x | 1.0 |
| FPTAN | `sincos_with`, `tan_with` | | the FPREM1 remainder against FLDPI / 2: magnitude <= pi/4, 64-bit significand |

So the deep domains are narrow: F2XM1 on [-0.5, 0.5] (and [0, 0.5] alone for EXP); FYL2X with y
one of two constants and x a binary64, plus the binary64 pairs of the direct power; FPATAN with
one operand equal to 1; FPTAN on [-pi/4, pi/4]. How often each site runs per function and bank row
is dc-xado4's measurement, with the counting backend of dc-gj1cr.9.

### 5.2 What is known per instruction

Rates are shares of random extended operands on which two answers differ, always by one unit of
the 64-bit significand (dc-as2q1: 783,186 inputs, hosts dna-koderbot, xladn, dna-firehorse, kode-fi).

| Instruction | Intel vs exact rounding | AMD vs exact rounding | Intel vs AMD | Shape known |
|---|---|---|---|---|
| F2XM1 | 10.05% | 2.6% | 9.9% | none |
| FYL2X | 6.53% | 2.1% | 6.3% | Intel: log2(x) chopped to 67 significant bits, times y exactly, rounded once (lane fsp1, fitted from probes). Built into `Soft-Intel` and re-measured here: 8,192 of 8,192 rows as LN and LOG10 call it, 4,092 of 4,096 random operands to nearest and 4,096 of 4,096 under each directed mode (CLAIMS.md). AMD: that form does not fit |
| FPATAN | 2.77% | 1.7% | 1.6% | none |
| FPTAN | 4.71% | 2.2% | 4.5% | none |

Every other shape note of lane fsp1 is unproven and is re-derived here from new probes (clean-room
ruling on dc-as2q1).

### 5.3 The method, the same for each of the four

1. **Map** (one lane per instruction, all five hosts). Deep sets per call shape of 5.1: 2^22
   operands drawn over the shape's whole domain, 256 walks of 4,096 consecutive significands
   placed by binade and position in the binade, and the special set, each under RN, RD and RU with
   the status word. Digests per 65,536-row chunk and host; the classes follow from equal digests.
   Outputs: the classes; per class the interval of the internal value per operand; per walk
   whether one smooth error explains it and its value; the located places where the error jumps
   (table intervals, reduction boundaries), found by bisection on the operand as edges are found
   for Excel's functions; the Intel against AMD differing rows per call shape with counts.
2. **Shape.** Hypotheses come from the map (where the error is smooth, where it jumps, how wide
   the internal value is) and from public descriptions used only as hypotheses (the SDM's accuracy
   notes; the AMD K5 paper in ARITH-12, 1995, for a table-and-polynomial design). Two candidate
   shapes are separated by frozen operands on which they differ, drawn before the hardware is
   asked, as candidates are separated for Excel. A reference with tail bits is needed: the exact
   result to 128 bits (the floor at 64 bits and the next 64), from the software x87's 128-bit
   arithmetic.
3. **Constants.** Once the shape reproduces the intervals wherever it has no free constant, the
   constants (table entries, polynomial coefficients, internal widths) are solved from interval
   constraints, each constant from the rows that isolate it.
4. **Model.** `Soft-Intel` and `Soft-AMD` in calc-func (dc-gj1cr.9) carry the model. Acceptance per
   instruction and class: zero differing rows on the map sets (2^22 chain rows per call shape,
   256 x 4,096 walk rows, the special set) under RN, RD and RU, then
   zero differing rows on a holdout of 2^20 operands per call shape whose seed is drawn after the
   model is frozen. Until then the label is the count. A change to `soft87::amd`, the answer of the
   wasm32 and `soft-x87` builds, is also scored against AMD Excel before and after: `cargo test -p
   calc-func --features soft-x87` (the pinned witness sets) and, once it can run on that backend,
   the full witness bank (dc-6ndeo). It lands when it wins on net, every lost row listed with its
   owning bead.
5. **Stop rule.** If after the map more than 1% of a chain shape's rows need the internal rounding
   sequence and the residual shows no structure by operand bits, the model lane for that
   instruction and class stops at a partial model with its residual rows counted, and the class
   stays a bookkeeping matter (function-test-portfolio.md, section 7).

### 5.4 Order and what each buys

FYL2X first (61 of the 78 transcendental calls of the 13 known binomial rows; a shape on Intel
already), then F2XM1 (the other 17, and every EXP), then FPATAN (ATAN differs on about 1 published
result in 100,000), then FPTAN (largest input-dependent part, smallest payoff). AMD is the class
that matters for the product, because Excel's reference machine is AMD and the browser build
answers through the model.

## 6. Milestones, one lane each

Hosts: K = dna-koderbot (Intel), X = xladn (Intel), F = dna-firehorse (AMD), R = kode-fi (AMD),
**W = the Windows Ryzen (steps marked W run on Windows and need the coordinator)**.

| Milestone | Bead | Hosts | Acceptance |
|---|---|---|---|
| M1 inventory and plan | dc-gj1cr.1 | K | this document set; settle and canary measured on K |
| M2 runner on five hosts | dc-gj1cr.2 | K, X, F, R, **W** | `selftest` passes and `canary` gives the same 862 argument digests on all five (same inputs everywhere); the Windows build is native (`cargo build --release` in `tools/x87-atlas`), microcode passed by `--microcode` |
| M3 recipes in the generator language | new bead (HARNESS.md, section 3) | K | the canary sets expand from recipe text in `tools/calc-verdict` with the same 862 argument digests as the built-in sets, natively and in the browsers; the smart fuzzer's golden vectors unchanged |
| M4 longitudinal table | dc-gj1cr.3 | K, X, F, R, **W** | `hosts/<host>/canary.tsv` and `settle.txt` for five hosts; the 862 x 5 table; every differing line outside D and E explained or filed; the settle differences between vendors listed as `DIFF` claims; the keeper rule of section 4 in place |
| M5 FYL2X map | dc-gj1cr.5 | all, **W** | section 5.3 step 1 for `log_with` (two constants) and `pow_direct`: 3 x 2^22 chain rows, 256 walks, three control words, per host; classes named; Intel shape re-tested on intervals; AMD error map |
| M6 FYL2X models | dc-gj1cr.5 | K, F, **W** | Soft-Intel and Soft-AMD FYL2X: zero differing rows on M5's sets and on the 2^20 holdout per call shape and class, or the stop rule with counts |
| M7 F2XM1 map, M8 F2XM1 models | dc-gj1cr.4 | as M5, M6 | as M5 and M6 on [-0.5, 0.5]: 2 x 2^22 chain rows (EXP's half and the signed range) |
| M9 FPATAN map and models | dc-gj1cr.6 | as M5, M6 | three call shapes: 3 x 2^22 chain rows |
| M10 FPTAN map and models | dc-gj1cr.7 | as M5, M6 | one call shape: 2^22 chain rows on [-pi/4, pi/4] |
| M11 the software x87 as a full x87 | new bead | K, F | precision control ignored by the transcendentals, FSCALE and FRNDINT; extended denormal results; unsupported encodings give the indefinite; NaN operands propagate as measured; flags (PE, C1, DE, UE, IE, ZE) returned beside the value: the canary `special` sets equal the hardware on every row (today for example FADD 1,341 of 2,209 and FYL2X 1,352 of 2,209 on K) |
| M12 the rest deep | dc-gj1cr.8 | all | FYL2XP1, FSIN, FCOS, FSINCOS as 5.3, including the wide set and the 66-bit pi |
| M13 vendor selection, improved in place | dc-gj1cr.9 | K, F, **W** | the backends exist (this round); each model lane updates the labels; the bank numbers of dc-xado4 per backend |

**The Windows Ryzen steps** (it is the only physical host and Excel's machine): M2 (build and
`selftest`), M4 (`canary`, `settle`), and the map and holdout runs of M5 to M10. Each is one
command with a fixed output file; none needs Excel. They are listed for the coordinator in the
lane's RUN-ON-WINDOWS file as they come due.

## 7. What can go wrong

- **A class splits.** Zen 1 and Zen 2 gave equal bits on 783,186 rows, but the Ryzen has not run.
  If it differs from the EPYC hosts, the reference class is the Ryzen and the AMD model is fitted
  to it; the EPYC class becomes a second model or a listed difference.
- **A microcode update changes a result.** The longitudinal rule catches it; the claim keeps both
  revisions.
- **A virtual machine does not run the instruction on the processor.** KVM does not emulate x87
  instructions in normal operation, and every host repeats its own results, but a claim about a
  class rests on the hosts that showed it; the physical Ryzen is the anchor for AMD. An Intel
  anchor on bare metal needs the owner's yes for a new host.
- **The model work stalls on one instruction.** The stop rule of 5.3 keeps the lane honest and the
  label truthful; the other instructions do not wait.
