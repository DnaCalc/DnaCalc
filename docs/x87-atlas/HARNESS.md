# The x87 atlas: the probe harness

Part 2 of the atlas (dc-gj1cr.2). Section 1 is what exists and runs; sections 2 to 5 are the
design it grows into; section 6 is what the smart fuzzer gets back.

## 1. The first version: `tools/x87-atlas`

A standalone tool: its own workspace, no dependencies, x86-64 only, so one folder builds offline on
every probe host. It reads three files of the repository by path and copies none: the software x87
(`crates/calc-func/src/ported/excel_numeric/soft87.rs`), the SHA-256 and the smart fuzzer's counter
generator (`tools/calc-verdict/src/sha256.rs`, `generator/counter.rs`).

```
cd tools/x87-atlas && cargo build --release
target/release/x87-atlas cpu            # the fingerprint
target/release/x87-atlas selftest       # 15 fixed facts, 72,000 exact rows against the software x87
target/release/x87-atlas settle  > settle.txt
target/release/x87-atlas canary  > canary.tsv         # 455 digest lines, 1,067,500 rows, 8 s
target/release/x87-atlas canary --only FYL2X --rows rows/   # the rows of one instruction
target/release/x87-atlas diff a/FYL2X.random.133f.tsv b/FYL2X.random.133f.tsv
```

On Windows the same commands run from a native build; the microcode revision is passed as
`--microcode <hex>` (PowerShell: `(Get-ItemProperty
'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0').'Update Revision'`), because the tool
reads it only from `/proc/cpuinfo`.

**One execution.** `FNINIT`, load the control word (the six exceptions stay masked), load the
operands with `FLD m80` (which raises nothing), run the instruction, read the status word, store
the result or results with `FSTP m80`, restore the caller's control word. Operand `a` is ST(1),
`b` is ST(0). The status word is kept whole except TOP. 40 instructions and forms are wired: the
six arithmetic operations and FSQRT, FPREM, FPREM1, FRNDINT, FSCALE, FXTRACT, FABS, FCHS, FXAM,
FTST, FCOM, FUCOM, the stores FSTP m64 and m32, FISTP m64, m32 and m16, FISTTP m64, FBSTP, the
seven constants and the eight transcendentals. The memory and integer forms of the arithmetic, the
narrow loads, FILD, FBLD and FCOMI are not wired yet.

**Rows** (TAB separated, LF): an argument row is `INST cw a b`, an answer row `r1 r2 sw`; a value
is 20 hex digits, a word 4, `-` where there is none.

**Digests.** Per (instruction, set, control word): the argument digest is SHA-256 of
`dnacalc-x87-args/1`, LF, and the argument rows; the answer digest is SHA-256 of
`dnacalc-x87-answers/1`, LF, the argument digest, LF, and the answer rows. Two hosts that print
the same argument digest ran the same inputs; the same answer digest then means the same results
and status words on every row, with no row stored.

**Sets** are index-addressed (`len()`, `at(i)`) and drawn with the smart fuzzer's counter (key =
SHA-256 of `dnacalc-gen/1`, batch `x87/<INST>/<set>`, axis `a` or `b`, seed 1; the exponent, the
64-bit significand and the sign are three domain-separated words at the same index). They are
written in Rust in `src/sets.rs` until section 3 exists.

**The software x87 beside the hardware.** Each digest line also gives the rows on which the
software x87 returns the hardware's value, where it models the instruction. That is the measured
state of a model, per set, and it changes when the model does.

Measured on dna-koderbot: `canary` takes 7.8 s for 1,067,500 rows, the software x87 included on
557,468 of them; `settle` 4.7 s; two runs are byte-identical.

## 2. One language or a sibling form

**Decision: extend the generator language; keep the runner a sibling.** The inputs of an x87 probe
are what `dnacalc-gen/1` already describes: named axes, products, samples drawn by counter, walks
around centres, index addressing, exhaustive against sampled claims, digests per chunk. Writing
them a second time would give two counters, two identities and two digest framings to keep equal.
What does not fit the interpreter is running the instruction: inline x87 assembly is native-only
and x86-only, and `tools/calc-verdict` is portable. So:

- the interpreter (`tools/calc-verdict/src/generator`) gains a second value domain and expands
  x87 recipes on every platform, including the browsers (where the software models run them);
- the runner stays a native tool that asks the interpreter for rows. It becomes `cargo xtask x87`
  in `tools/xtask-harness` with the instruction table of `tools/x87-atlas/src/hw.rs`. The standalone
  tool remains as the dependency-free runner for a host without the workspace: it reads expanded
  argument rows from a file (`x87-atlas run rows.tsv`) and prints the same digests.

The first version's built-in sets are the conformance data for that step: the recipes below must
expand to the same 455 argument digests.

## 3. The language extension: `gen 2`

A `gen 1` recipe keeps its meaning and its identities. A batch may declare a domain:

```
gen 2
batch x87/FYL2X/chain-ln
  domain ext80
  claim  sampled: LN as Excel's chain calls it, FLDLN2 times log2 of a positive binary64
  call   FYL2X(y, x) under cw
  y    = rom FLDLN2
  x    = f64 loguniform 2^-1022..2^1023
  cw   = words 133f 173f 1b3f
  space  cw * sample 4096 of (x) seed 1
  out    r1 sw

batch x87/FADD/special
  domain ext80
  claim  exhaustive: every pair of the 47 special and edge encodings, six control words
  call   FADD(a, b) under cw
  a    = encodings special/1
  b    = encodings special/1
  cw   = words 133f 173f 1b3f 1f3f 123f 103f
  space  cw * a * b
  out    r1 sw
```

| Addition | Meaning |
|---|---|
| `domain ext80` | Axis values are 80-bit images. Every encoding is admitted: signed zeros, denormals, infinities, NaNs with payloads, the unsupported encodings. (The `value2` domain of `gen 1` refuses -0 and subnormals because Excel's transport cannot carry them.) A third domain, `f64`, admits all 2^64 binary64 patterns for engine-against-engine batches |
| `ext <20 hex>` in a `list` | A literal image |
| `ext loguniform 2^A..2^B [signed]` | Binade by `mulhi`, a 64-bit significand with the integer bit set, an optional sign: three domain-separated counter words at the index, as the first version draws |
| `f64 <axis>` | Any `gen 1` numeric axis, loaded exactly (53-bit significands: what Excel's chains load) |
| `sigwalk <centre> A..B` | Consecutive 64-bit significands from a centre, staying in its binade |
| `encodings <name>` | A named, versioned list of special and edge encodings (`special/1` is the 47 of the first version) |
| `rom FLDPI` and the other constants | The 64-bit constant under RN |
| `words <hex>...` | Control words. A control word is an environment axis: it is not an operand, it enters the argument digest, and `call ... under cw` binds it |
| Derived values | `+ - * /` and `sqrt` at 64 bits round-to-nearest (the software x87's exact operations, the same on every platform), `nextup`, `nextdown`, `neg`, `abs`, `scale2(x, k)` |
| `call INST(a, b) under cw` | Operands in stack order: the first is ST(1) |
| `out r1 r2 sw` | The answer tuple the digest covers: results and the status word. A model that returns values only is compared on `out r1` |

Framing follows the smart fuzzer's section 5.1 with two new token kinds, `x` (20 hex digits) and
`w` (4): the argument digest hashes arity, kinds and length-framed tokens after
`dnacalc-batch-args/1`; the answer digest binds to it. The text rows of the first version are its
own identity (`x87-canary/1`); the recipe form starts as `x87-canary/2`.

## 4. Manifests, differing rows, classes

One manifest per (recipe call, host key), in the fuzzer's form with a host where it has Excel:

```
manifest dnacalc-x87-manifest/1
host <host_key>
chunk <chunk_number> <arg_digest> <answer_digest>
listed <chunk_number> <arg_digest> <zero_based_offset> <reference> <answer_tokens>
```

- **Host key**: SHA-256 of canonical JSON of the fingerprint (vendor, family, model, stepping,
  CPUID leaf 1 EAX, brand string, hypervisor vendor, microcode revision, operating system). The
  class (`INTEL-6-60`) is a label over host keys with equal digests.
- **Chunks** of 65,536 rows. A light set is one chunk per line as today.
- **Listed rows** are kept only where something differs, as the fuzzer keeps Excel's answer only
  where a platform class differed: for a software model, the hardware's answer on each row the
  model misses (`reference` names the model and its commit); for two classes, the rows of the
  second class that differ from the first. A model is verified offline exactly as section 5.2 of
  the fuzzer plan verifies an engine: substitute the listed answers and reproduce the hardware's
  digest. A model's label "equal on N of M" is M minus the listed rows.
- **Cross-host diff**: compare digest files; for each differing line both hosts dump that line's
  rows (`canary --rows`, later `x87 rows <locator>`) and `diff` lists the differing ones. Rows of
  the light set are committed under `docs/x87-atlas/hosts/<host>/`; deep rows go to R2.
- **Locator**: `x87:<run id>:<index>`, as `gb:<run id>:<index>`.

## 5. What the runner still needs

1. The memory and integer forms, FLD m32/m64, FILD, FBLD, FCOMI (inventory groups A and B).
2. A reference with tail bits: the exact result to 128 bits, exported by the software x87, so a
   probe row can carry "floor at 64 bits and the next 64 bits". The interval method of PLAN.md
   5.3 needs it; lane fsp1's throwaway probe had it as a hook in a copy.
3. `x87-atlas run <rows.tsv>` for expanded recipes, and the `cargo xtask x87` front (run, rows,
   diff, verify a model against a manifest).
4. Threads: one core ran the light set at 137,000 rows a second with the software x87 beside the
   hardware (1,067,500 rows in 7.8 s). A deep set of 2^22 rows under three control words is then
   about 90 s per call shape, so threads are a convenience.

## 6. What the smart fuzzer gains

1. **Value domains.** With `domain f64`, recipes can enumerate -0, subnormals, infinities and NaN
   payloads for `batch diff` between our own platforms (hard x87, software x87, wasm), which
   `gen 1` refuses and leaves to hand probes (its section 12). That is where our classes differ.
2. **Environment axes.** `words` and `under` make a setting an axis of a batch. The same construct
   carries Excel's environment (1904 dates, precision as displayed, calculation mode, separators)
   so a batch can sweep a setting instead of one hand-made manifest per key.
3. **Declared answer tuples.** `out` gives a batch several outputs per invocation: a value with its
   flags here, a spilled array's cells or a result with its number format there.
4. **A fast oracle for the diamond tools.** Ulp walks, edge bisection, period detection and the
   dense sample of a region (fuzzer plan section 7, step 4) can be built and tested against a
   processor at millions of answers a second, then pointed at Touchstone. The x87 edges found this
   round (FPTAN's directed rounding below 2^-32, F2XM1 at magnitude 1) are test cases with known
   positions.
5. **Attribution of a class difference.** With the recording backend of dc-gj1cr.9, a function
   invocation that differs between two of our platform classes lists the instruction calls it
   made; if one is a listed row of the atlas for those classes, the difference is explained
   without asking Excel. Section 5.3 of the fuzzer plan asks for exactly this split ("separate
   arithmetic/flush behaviour from transcendental instruction differences").
6. **Constructed midpoints.** The 128-bit reference lets a generator construct operands whose
   extended result is within k units of a binary64 midpoint: exactly for multiply, divide and
   square root, by search for the transcendentals. That is the constructed form of the lesson
   "extended-precision products on a binary64 tie" (last-bit guide, entry 64), the form the
   fuzzer plan says to write whenever the rule is understood.
7. **A second consumer of the counter and of index addressing**, checked on five hosts and two
   operating systems on every run: the first version already reuses `counter.rs` unchanged.
8. **A fuller platform class key.** The fingerprint adds the microcode revision and the hypervisor
   to (backend, CPU family and model, C runtime), and shows that a virtual machine's CPUID names
   the hypervisor's model.
