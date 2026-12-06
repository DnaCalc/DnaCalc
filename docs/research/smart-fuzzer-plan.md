# Smart-fuzzer plan: the generator batch level

Reviewed 2026-12-06. The two Fable prototypes and the Neon reproduction measured the behaviour in sections 2, 9 and 10. They used earlier digest formats and, for some samples, an earlier generator. Those measurements identify experiments to reproduce. Capture new manifests with the protocol in section 5.

Run material on dna-firehorse lives in `~/codex-runs/fsf1/`, `fsf2/` and `fsn1/`. The revised bead tree, Windows handoff and delivery report are in `~/codex-runs/fsr1/`. The portable reference fixtures live under `tools/calc-verdict/tests/fixtures/generator/`.

## 1. Decisions

The steered fuzzer discovers boundaries. A generator batch enumerates a fixed set of cell invocations from a recipe and a 64-bit index. Lanes compare candidates on the same host. A scheduled runner captures full SHA-256 digests of Excel's answers and confirms individual differences through Touchstone. Keep the corpus, Witness Bank and batch counts separate.

A batch report names the function, exact input set or sampling distribution, distinct invocations, distinct discrepancies, open clusters, verified commit, Excel key and engine platform class. An unexplained chunk has an unknown discrepancy count. A diamond is a difference reproduced on a single, serial Excel call. Its bank row, cluster and standing recipe preserve what a fix must reproduce across the neighbourhood and siblings.

The reference host runs our evaluator on the Ryzen that runs Excel. The Linux EPYC and Windows Ryzen observations have distinct class keys. GB.W tests where their behaviour agrees. Historical detection power measures performance on those particular fixes. Archive eligibility also requires prospective evidence, protected edge coverage, exactness dwell and zero open clusters (section 8).

## 2. Why this shape

### 2.1 Two batches run by hand

To test the idea before planning around it, round 1 ran one batch by hand: 1,000,000 BINOM.DIST
invocations in 16 chunks of 62,500, with `n` uniform in 1..3,999, `k` uniform in 0..n, `p` uniform
in (0, 1) and the mode alternating. Excel answered through Touchstone; the engine at master was
called through `calc_func::invoke` from a throwaway program outside the repository. Section 10 has
the commands. What it showed:

| Finding | Numbers |
|---|---|
| The bank's "every row" did not survive a million rows | 12 discrepancies in 1,000,000, where the full bank is reported at 71,359 of 71,359 for BINOM.DIST (dc-j9k.76 close note). All 12 were re-asked singly and in serial order; Excel repeated all 12 |
| Discrepancies split by our own platform | On the Intel host: 5 rows differ with both x87 backends (+1, +5, -47, +617, -830 ulp); 7 differ only with hard x87 on Intel Haswell and match with the software x87; 1 matches on Intel hardware and is 979 ulp off with the software x87. Round 1 read the 5 as engine defects. Round 2 ran the same rows with hard x87 on an AMD EPYC: **all 13 equal Excel, and the million has 0 discrepancies there** (section 10, row 20). All 12 Intel rows are CPU differences; the software x87 has 6 rows of its own |
| Digests work as planned | Excel's 16 chunk digests were equal on three runs. Our hard-x87 answers reproduce 8 of 16 digests as they are and 16 of 16 once the 12 listed rows are replaced by Excel's recorded answers. The soft-x87 answers reproduce 15 of 16 after the same replacement, and the one failing chunk is the chunk holding the soft-only row. No Excel was asked for this check |
| A uniform sample has no power against the last fix | The engine from before dc-j9k.76 (`2859bb3f0`) gives the same 12 discrepancies; the fix changes none of the million rows |
| A designed batch finds it at once | The fix replaced `1 - p` by the x87 subtraction stored to binary64, which can differ only for `p` below 2^-12, on a rounding midpoint. A batch with `p = j * 10^-6` for j 1..488 (1,486,448 invocations) has 116 rows on which the engines before and after the fix differ, all in mass mode at one of the 488 probabilities, `p = 0.000222`. Excel was asked those 116 rows: 116 of 116 equal the engine after the fix. A sampled batch with `p` log-uniform in [2^-40, 2^-11) has 10 such rows in 1,000,000, and Excel agrees with the fixed engine on 10 of 10. A batch constructed from the rule itself (`p` one to three doubles away from `(2j + 1) * 2^-54`, where `1 - p` lands on a midpoint) has 39,614 such rows in 1,000,000; Excel agrees with the fixed engine on 300 of 300 sampled |
| Our side is the cheap side | One thread: 307,000 rows per second with hard x87 in release, 39,000 with the software x87, 28,000 unoptimised. Eight threads: 1,640,000, 246,000 and 141,000. Unoptimised and release answers are identical on 2,000,000 rows |

The 13 rows are listed in appendix B with their answers on all three platform classes. The
coordinator recorded them on 2026-12-05 (5 on dc-ymjf.2.25, 7 on dc-ymjf.7, 1 as dc-d24r4);
round 2's AMD run moves the 5 from the first bead to the other two, and says so on all three.

Round 2 then ran the first recipe of section 3.1 end to end against Excel, three times
(`binom.dist/small-exhaustive` for BINOM.DIST, 4,294,290 invocations in 66 chunks; section 10,
rows 23 to 28 and 41):

| Finding | Numbers |
|---|---|
| The rate holds when the client host is free | 57.6 s for 4,294,290 calls (74,500 per second), four chunk requests in flight; round 1 measured 75,000 on the million. The second run took 93.5 s (45,900 per second) while this host was also compiling; which side was the slow one was not measured |
| The digests repeat | 66 of 66 chunk digests equal in all three runs. In the second, 61 of the 66 chunks were split differently between workers w1 and w2; the third was answered by a fresh Excel 41 minutes after the first |
| An exhaustive batch over typed values finds what sampling cannot | 9 discrepancies with hard x87 on AMD, all of one shape: `BINOM.DIST(n-1, n, 0.9, TRUE)`, +1 or -1 ulp (one +2). Excel repeated all 9 singly and in serial order. A uniform `p` never equals the typed 0.9 |
| The neighbourhood is sharp | Asked of Excel around the 9 rows (27,197 calls): the difference exists only at exactly `p = 0x3feccccccccccccd` (none of the 8 neighbouring doubles), only at `k = n - 1` in cumulative mode (not at `n - 2`, `n - 3`, not in mass mode, not at the mirrored `k = 0, p = 0.1`), and at 92 of the 512 values of `n` in 1..512. No other two-decimal `p` shows it for `n` up to 256. This is what an equality case of a branch test looks like (appendix C) |
| Offline verification works on an exhaustive batch | Hard x87 on AMD reproduces 58 of 66 digests as they are and 66 of 66 with the 9 listed rows replaced by Excel's answers |
| The browser's route has its own rows | The software x87 differs from AMD hardware on 57 further rows of this batch, for example `BINOM.DIST(1, 8, 0.156, FALSE)` by 1 ulp; with the 9 listed rows replaced it reproduces 31 of 66 digests. Excel was not asked: the digests already say that Excel equals AMD hardware on those 57 rows |
| Excel's oddities are part of the digest | 64 of the invocations answer `#NUM!` in Excel and in our engine: `BINOM.DIST(0, n, 1, FALSE)` for `n` 1..64 |

### 2.2 The lopsided scope

The owner's example was a lane report of "BINOM.DIST 23,761/23,761, BINOMDIST 2,113/2,113,
BINOM.INV 382/382". Besides the results above, three facts show how little such a line says.

- The steered fuzzer's own BINOM.DIST cases are mostly outside the function's domain. A local dry
  run of 50,000 cases gave 35,074 `#NUM!` predictions and 14,202 numbers (28%). The generic
  regions sample signs, magnitudes and types, which is right for finding error-path differences
  and wrong for measuring the numeric kernel.
- The steered fuzzer itself, run live on BINOM.DIST in round 1 with 5,000 cases, reports
  "5000/5000 matched (100.0000%)", 0 clusters. 1,440 of those cases were numbers.
- The earlier binomial defect was found by volume, not by the bank. Lane lx6 asked 100,000 fresh
  rows and found 88 misses (last-bit guide, "BINOM.DIST mass misses at large n"), while the bank
  stood near 71,042 of 71,359 (`docs/fuzz/order.tsv`).

### 2.3 Why open-loop

The steered fuzzer draws from one sequential random stream; what it keeps depends on local
ranking, on duplicates seen so far and, from the second round on, on Excel's answers
(`steer.rs:258`, `oracle.rs:2307`). That is what makes it good at discovery, and it is why its
cases cannot be addressed by index or re-created on another platform without replaying the whole
run. A batch gives up adaptivity and gets four things in return: random access, offline checking,
cross-platform checking, and counts that mean the same thing every time they are quoted.

### 2.4 Why digests

The storage rule (dc-ztvv.26.7) says: store recipes, seeds and versions, never matching readings.
A digest keeps to that rule and still makes the readings verifiable. If our engine reproduces a
chunk's digest, then our answers are Excel's answers for all 65,536 invocations, shown without
Excel and without a stored value. If it does not, the listed discrepancies explain the chunk or
they do not, and only in the second case is anything more needed. The same digests compare two
Excel builds or two Excel CPUs chunk by chunk, and compare our own platforms with each other.

The coordinator decided on 2026-12-06 that digests fit the storage rule. The sentence that joins
dc-ztvv.26.7: **"A digest of Excel's answers for a chunk of a generator batch is provenance, not a
reading: no answer can be recovered from it, so it is stored with the recipe, the Excel build and
the CPU. Excel's answer itself is stored only for an invocation on which one of our platform
classes has differed from Excel."**

### 2.5 Why designed generators and not only volume

Sections 2.1 and 9.5 are the argument. For BINOM.DIST, volume from a plain distribution found
nothing on the measured EPYC: the hand-run million and the counter-generated uniform million
both have 0 discrepancies with hard x87 on AMD (the 12 rows on Intel were CPU differences). For
BINOM.DIST.RANGE a uniform million has 80. The other 745 of the preview's 825 discrepancy rows
came from designed batches: a typed grid, an edge walk, a sample centred on the mode at large
counts, a lesson. A uniform `p` is below 2^-12 once in 4,096 rows, only a small share of those
sit on a midpoint, and it never equals a typed 0.9. Even the decimal grid met the complement
midpoint at one probability in 488. Generators have to be aimed at where
programs of this kind go wrong: decimal-typed values, dyadic values, small and near-one
probabilities, integer limits, flush thresholds, ties. That knowledge already exists in the
last-bit guide; the lesson mechanism (section 7) turns it into recipes. A uniform sample stays in
each function's set as a control that estimates the background rate.

### 2.6 How this keeps the last-bit guidelines

| Guideline | Where the plan holds it |
|---|---|
| Probe the shape first; fit constants once the shape is known | A batch is a mapping instrument. Its output is where discrepancies sit by axis and by our own code path. Diamond exploration (section 7) reports sensitivity per axis, edges and periods before anyone writes a hypothesis. |
| A match percentage is no training signal | Batches and digests test a finished candidate and list what it gains and loses. They are never the objective of a search: no tool in this plan tunes a constant against batch counts or digests. Candidates are separated by frozen rows on which they differ (guide entries 44 and 66); `batch diff` finds those rows offline, and only they are asked of Excel. |
| Bit-match Excel always, including its oddities | Comparison is bitwise through the one verdict path, with typed errors. There is no tolerance anywhere. A typed refusal by our engine counts as a failure. |
| Re-check sampled last-bit mismatches on real Excel | Every discrepancy is re-asked singly and in serial order on the worker with multithreaded calculation off before it is banked (guide entry 39). Done for the 13 rows of round 1 and the 9 of appendix C; the other preview rows wait for GB.3b. |
| The CPU and Excel build are part of every answer | A manifest belongs to one Excel key (full environment fields in section 5.1). Every report line names it, and names our platform class. Section 2.1 shows why our side needs this as much as Excel's. |
| Landing rule: zero losses is not a veto | `batch diff` and `batch verify` list the rows a change gains and loses, each with its batch reference, so the lane can classify the losses and give each cause an owner. |

## 3. The generator representation: `dnacalc-gen/1`

### 3.1 A recipe

```
gen 1
batch binom.dist/small-exhaustive
  claim  exhaustive: every n <= 64, every k <= n, every 3-decimal p in [0, 1], both modes
  call   BINOM.DIST(k, n, p, cum)
  call   BINOMDIST(k, n, p, cum)
  n    = ints 0..64
  k    = ints 0..n
  p    = dec 0.000..1.000 step 0.001
  cum  = list FALSE TRUE
  space  n * k * p * cum

batch binom.dist/small-p-decimal
  claim  exhaustive: p = j * 10^-6 for j 1..488 (all below 2^-11), n 1..256, six positions of k, both modes
  call   BINOM.DIST(k, n, p, cum)
  call   BINOMDIST(k, n, p, cum)
  p    = dec 0.000001..0.000488 step 0.000001
  n    = ints 1..256
  k    = distinct(0, 1, floor(n / 4), floor(n / 2), n - 1, n)
  cum  = list FALSE TRUE
  space  p * n * k * cum

batch binom.dist/large-n-sampled
  claim  sampled: n log-uniform in [2^7, 2^31), k within 64 of the mode, p uniform 53-bit
  call   BINOM.DIST(k, n, p, cum)
  call   BINOMDIST(k, n, p, cum)
  n0   = loguniform 2^7..2^31
  n    = floor(n0)
  p    = uniform 0..1
  d    = randint -64..64
  k    = clamp(floor(n * p) + d, 0, n)
  cum  = list FALSE TRUE
  space  sample 4000000 of (n0, p, d, cum) seed 1
```

A batch has a name, a claim line, one or more call templates, axes and one space expression. Each
(batch, function) pair is one run with its own count. An exhaustive claim means that the batch covers every member of the input set its claim describes. A call may omit a space axis and several rows may yield the same typed invocation. Report total rows and distinct invocations side by side for each function. The first batch enumerates
2,145 x 1,001 x 2 = 4,294,290 invocations per function in nine lines. The second is the batch that
detected the dc-j9k.76 fix in section 2.1.

### 3.2 Axes

| Kind | Example | Values |
|---|---|---|
| Integer range | `ints 0..64`, `ints 0..n`, `ints 0..1000 step 8` | Integers as doubles. A bound may name an earlier axis. |
| Explicit list | `list 0 0.5 1 0x3fefffffffffffff TRUE "a" #NUM! blank` | Decimal text, hex bits, booleans, text, error values, blank. |
| Decimal-typed grid | `dec 0.000..1.000 step 0.001` | The double nearest to each decimal string, which is what a user typing the value gets. Computed as a correctly rounded division of two exact integers. |
| Dyadic grid | `dyadic 0..1 / 2^10` | `j / 2^m`, exact. Makes powers and complements exact (guide entry 17). |
| Binades and decades | `pow2 -1022..1023`, `pow10 -300..300 x 1 2 5` | Powers of two built from bits; decimal-typed powers of ten. |
| Ulp walk | `ulps 0.9 -64..64`, `around edges -8..8` | Consecutive Value2-exact doubles around a centre or around every value of another axis. Uses the existing compact coordinate (`rng.rs`: no subnormals, no -0). |
| Random draws | `uniform 0..1`, `loguniform 2^-60..2^60`, `randint 1..2000`, `mantissa` | Counter-based: the value depends only on (batch, axis, seed, index). |
| Stratified | `strat 0..1 in 1000` | Index `i` falls in stratum `i mod 1000` with a counter-based jitter. |
| Derived | `k = clamp(floor(n * p) + d, 0, n)` | Expressions over earlier axes with `+ - * /`, unary minus, `floor`, `trunc`, `min`, `max`, `abs`, `sqrt`, `nextup`, `nextdown`, `pow2(i)`, `pow10(i)` for i 0..22, and `powi(x, i)` by a fixed multiplication order. |
| Distinct set | `distinct(0, 1, floor(n / 2), n)` | The listed expressions with repeats removed, so small `n` does not repeat an invocation. |
| Joined axes | `cat(dec -2.000..2.000 step 0.001, pow10 -12..12 x 1 2.5 9.995)` | The values of the first axis followed by those of the second, under one name. Plain concatenation: a value in both parts appears twice, and `--check` reports it (section 3.5). |

Frontiers found by the steered fuzzer enter as explicit hex centres with an ulp walk around them.
Appendix A writes recipes for four unlike families to test that these kinds are enough.

### 3.3 Spaces and index addressing

- `a * b` is a product; the first axis varies slowest. The index is split in mixed radix.
- A product whose inner axis depends on an outer one (`n * k` with `k = ints 0..n`) is ragged. For
  each factor that a later factor depends on, the interpreter keeps a prefix-sum table of how many
  invocations each of its values heads (one table per combination of the outer values involved,
  built on first use) and finds the value by binary search. The tables of one recipe are limited
  to 2^24 entries in all.
- `a & b` is a zip of axes of equal length.
- `sample N of (...) seed S` has length N. For index `i`, every independent axis draws its own
  position from the counter generator, and derived axes are then computed. Sampling is with
  replacement; the tool reports the count of distinct invocations beside the total.
- `S1 + S2` concatenates spaces; the index ranges follow each other.

`len()` and `at(i)` are defined for every node, so chunk `c` starts at `at(c * 65536)` and any
invocation has the reference `gb:<run id>:<index>`. The reference is a locator for one version of
a recipe; an invocation's lasting identity is its function and argument bits.

This algebra was modelled in a throwaway script (`~/codex-runs/fsf1/w/gen1.py`, 90 lines, no
parser) and checked on nine recipes, among them a doubly ragged one (BINOM.DIST.RANGE's
`n * s * s2`) and a sampled one. The lengths are the ones this plan quotes; `at(i)` equals plain
nested loops on the first 30,000 indexes and the last index of every product; and the
`small-p-decimal` recipe re-creates the 1,486,448 rows measured in section 2.1 byte for byte. Two
things were learnt: an axis must give its length and its t-th value without building a list (the
model's `exact-steps` lookup took 9 ms until then), and joining two axes needs its own form
(`cat`), because a space-level `+` cannot bind one argument to two names.

### 3.4 Determinism rules

- **Counter-based generator.** `mix(key, i)` is the SplitMix64 output function applied to
  `key + (i + 1) * 0x9E3779B97F4A7C15`. `key` is the first eight bytes of
  SHA-256("dnacalc-gen/1", batch name, axis name, seed). Ranges are reduced by a 128-bit multiply,
  never by rejection, so one draw is always one call. The existing Xoshiro stream in `rng.rs` stays
  for the steered fuzzer; a stream cannot be entered at index `i`.
- **Exact arithmetic only.** Recipes use operations that IEEE 754 defines exactly (`+ - * /`,
  `sqrt`, floor, bit steps) and Rust's correctly rounded decimal parsing. There is no `exp`, `ln`
  or general `pow`: the playbook records that `powf` and `ln` differ by one ulp between glibc and
  ucrt. `loguniform` picks a random binade and a random mantissa, as `rng.rs` does today.
- **Value2-writable values only.** Writing to Excel's `Range.Value2` does not carry subnormals or
  -0 (`Range.Value2` reads do carry computed subnormals; see `docs/semantics/numbers-at-the-edges.md`,
  `NUM.SUBNORMAL.CELL-READ`). Because `gen 1` writes cell arguments through `Value2`, the generator
  refuses to emit a subnormal or -0, with an error that names the index. In-formula argument forms
  belong to dc-vs2xl.6 (with boundary rules under dc-rdyv3; section 12).
- **Identity.** The batch id and the run id are the full 64 hex digits of SHA-256 over canonical
  recipe text, as section 3.5 defines them. They are names. What binds Excel's answers to a batch
  is the argument digest of each chunk (section 5.1), so a rewritten recipe that enumerates the
  same arguments keeps its digests. Any change to the meaning of the language is a new version.
- **Golden vectors.** A committed table of (recipe, index, argument bits) is tested natively and
  in the browsers. That one test shows the generator is the same on every platform.

### 3.5 Portable reference and conformance

Use the reviewed Python model, six recipe files and both regenerated golden files in `tools/calc-verdict/tests/fixtures/generator/` as test data. Exercise all 39 batches, including appendix examples with overlapping exhaustive inputs. The 26-batch run in section 10 describes the earlier prototype. The corrected model supplies canonical text, full SHA-256 identities, golden arguments at specified indices and full-stream and first-chunk input hashes. Fixture digests are of generator inputs only. The 32 counter outputs include indices beyond wasm32 address space.

Both random access and sequential expansion use unsigned 64-bit indices and lengths, checked for overflow. Tables use bitwise numeric keys, so derived sizes distinguish both signed zeros. Arithmetic that yields NaN uses the fixed quiet-NaN bits 7ff8000000000000. Literal payloads and selected operands keep their bits. This keeps intermediate ragged lengths portable even when only finite values reach a call. Scan each call separately for `--check`, streaming length-framed typed argument identities into a set of 128-bit hashes. Keep the hashes only. Repeated values keep their original row indices and are allowed in exhaustive claims. Any sample term still forbids such a claim at parse time. For capture, the runner may ask Excel once per identical typed invocation at the same Excel key and restore its returned value at every matching recipe offset before hashing. Fresh serial audits and single confirmations still make independent requests.

| Point | Rule now |
|---|---|
| Identity | Three hashes, not one. The **batch id** covers the `gen` line, the batch name, the axis lines and the space line. The **run id** covers that plus one call line and names one (batch, function) run. The claim line is in neither, so correcting a claim or adding a second `call` line does not orphan a manifest. Canonical form: a line's tokens joined by one blank, literals as spelled, LF line ends |
| Comments | A whole line whose first non-blank character is `#`. `#` inside a line starts an error literal |
| `ulps` and `around` | One kind. The centre is a literal, one axis name or a parenthesised expression; the bounds are signed integer literals (`around x0 -2..2` cannot then be read as a subtraction) |
| Functions | `clamp(x, lo, hi)` is added (section 3.1 used it). `min` and `max` are defined by comparison, not by the platform's library |
| Key bytes | UTF-8 of `dnacalc-gen/1`, LF, batch name, LF, axis name, LF, the seed in decimal; the first 8 digest bytes read big-endian |
| `loguniform`, `mantissa`, `uniform`, `randint` | `loguniform 2^A..2^B` uses two domain-separated words at the same u64 index. The binade is `A + mulhi(u, B - A)`. The mantissa is the low 52 bits of the word whose key text appends LF and `mantissa`. Other random axes use one word. `mantissa`: `[1, 2)` from the top 52 bits. `uniform A..B`: `A + (B - A) * ((u >> 11) * 2^-53)` in that order with no fused multiply-add. `randint A..B`: `A + mulhi(u, B - A + 1)` |
| Text | Doubled quotes and `\\`, `\n`, `\r`, `\t`, `\uXXXX` escapes preserve UTF-16 code units, including isolated surrogates. Unknown escapes are refused. |
| `pow2`, `nextup`, `nextdown` | Parse both static `pow2` bounds in −1022..1023. A bit step requires a Value2-exact centre. |
| -0, infinities, NaN | Refused when they reach a call argument, with the index. `floor`, `trunc`, unary minus and `*` can produce -0 for ordinary inputs, so a recipe is admitted only after every index has been expanded once (`batch expand --check`) |
| `strat` | Stratum `i mod K` puts two `strat` axes with the same K on a diagonal. A sample may hold one `strat` axis until a recipe needs two |
| `dec` | Plain decimals with at most 22 decimal places and scaled bounds below 2^53, so that one binary64 division gives the double nearest the decimal text |
| `dyadic A..B / 2^m` | `m` may be an axis name; `exact-steps` needs `alpha = j / 2^n` |
| `distinct` | Values in the order written, kept at their first occurrence |
| `sample` | Axes are drawn in the order listed and may read only axes listed before them; an enumerable axis draws a position `mulhi(u, length)`. A sample is a whole term of the space, never a factor of a product |
| Prefix tables | Needed only where a value changes how many invocations follow. The largest table among this plan's recipes has 900 entries |
| Argument forms | Every argument is a cell value (Touchstone kinds `n`, `s`, `b`, `e`, `z`). Literal forms (`S`, `B`) and omitted arguments have no syntax in version 1; a shorter call is its own batch. Section 4.3's "literal forms are separate invocations" waits for a version that has them |
| Mixed kinds | An axis that mixes kinds in one argument position makes a chunk request of several Touchstone groups; the digest is unaffected |

One count in section 9.1 is now exact: `p-edges` is 972,918 invocations with the 72 values of `n`
taken as 1..64 and 2^7..2^14. The model expands 199,000 rows per second by plain loops and 44,000
by `at(i)` in Python. At 93001da2f, the single-thread Rust CLI expanded and hashed the 4,294,290
small-exhaustive inputs at 1,086,839 rows per second on Linux EPYC. All 55 call templates matched
their first-chunk and full input hashes on Linux, Chromium and Firefox, covering 63,244,238 generated
invocations on each platform. Four recipes had repeated exhaustive inputs across five call templates.
The [fixture guide](../../tools/calc-verdict/tests/fixtures/generator/README.md) records the distinct
counts and the supported static integer bounds.

### 3.6 Relation to what exists

| Existing piece | What happens to it |
|---|---|
| Domain specs (`domain.rs`, `spec_gen.rs`) and hint files | Unchanged for the steered fuzzer. `cargo xtask fuzz batch draft --func F` writes a starter recipe from the merged spec and hints (integer ranges, specials, edges with ulp walks, relations as derived axes, error edges) and from the lessons that apply to the function's argument kinds. A lane edits and commits it. Recipes do not read hints at run time, so a hint edit never changes a committed batch. |
| `recipe.json` (`dnacalc-fuzz-recipe/1`) | Stays the run record of a steered sweep. A batch run writes a manifest (`dnacalc-batch-manifest/1`, section 5.1) that reuses its provenance fields. |
| `rng.rs` helpers (`f64_to_compact`, `step_ulps`, `is_value2_exact`, `pow2_f64`, `pow_u64`) | Shared with the generator, which lives in a portable crate so the browsers can run it. |
| Regions of the steered fuzzer | Unchanged in the first rollout. Later the generic regions can take their Round 0 cases from recipes; that is noted as a simplification, not planned work. |
| Round prediction files | A batch needs none. The prediction is a function of (commit, recipe), and the frozen prediction is the list of our chunk digests computed before Excel is asked. |

Code placement: the interpreter, digest and manifest types go in `tools/calc-verdict` (portable,
already used by calc-func's browser tests); the runner goes in
`tools/xtask-harness/src/fuzz/batch.rs`
and uses the existing Touchstone transport in `oracle.rs`, the witness call path and `judge_pair`
in `cluster.rs`. Recipes and manifests live in `crates/calc-func/batches/`.

## 4. Running batches against Excel

### 4.1 What Touchstone already does

`engines/excel/Program.cs` (lines 1147 to 1247) writes all arguments of a batch as one `Value2`
rectangle, assigns one R1C1 formula to the whole result column of a large group
(`=BINOM.DIST(RC[1],RC[2],RC[3],RC[4])`), calls `Application.Calculate()` once, reads results and
arguments back as one rectangle and marks any row whose input changed as unread. That is the grid
idea, already in service. The worker limit is 1,000,000 rows per batch and the protocol limit is
250,000 calls per group.

All three workers run on one machine: GOVERT-OMEN, AMD Ryzen 7 4800H (Family 23 Model 96), 16
logical CPUs, Excel 16.0.20625.20142. Workers w1 and w2 calculate on 4 threads (environment
`00851215b6f4`); w3 has multithreaded calculation off and serves serial requests (environment
`39fb1b4d1cf4`). There is one Excel CPU today.

### 4.2 The route for the first rollout

One scheduled runner, preferably local to the Windows broker at low priority, issues bulk requests, one batch at a time from one process. Group rows by Touchstone argument shape and restore their index order. Every request, including repeats, has a fresh id. Record request_id, worker, batch counter b and environment for every piece. The client must expose order=serial for audits and single re-asks.

Before a batch runs in full, the runner sends a cost ramp: 64, 256, 1,024 and 4,096 invocations
spread evenly over the batch's index range, one request at a time, each asked only if the time
predicted from the one before stays under 2 seconds. It stops the batch if the projected Excel
time for a chunk is over the recipe's budget. The worker's own limit is known: a batch may take
5 s plus the larger of 0.1 ms per call and four times the broker's estimate for the function
(`broker.py`, `BASE_DEADLINE_MS`), and six calls killed at that deadline within an hour close the
function to every lane (last-bit guide, traps). A deadline kill is never retried by the runner.
This matters on our side too: our own BINOM.INV once ran for 87 minutes at full CPU with no Excel
call (dc-ztvv.26.129), so every engine chunk runs in a watched child process.

Round 2 ran the ramp for BINOM.INV and CRITBINOM (section 10, rows 31 and 32). Excel's time for
64 calls is flat from `n = 2^6` to `n = 2^30` (0.20 to 0.37 s a request, the same as the transport
alone), and 4,096 calls with `n` log-uniform in [2^12, 2^31) take 0.66 s. So Excel's cost does not
grow with `n`, about 0.1 ms a call, and the bound `n <= 4,096` that round 1 put on the BINOM.INV
recipes is not needed for cost. All 11,584 ramp calls matched our engine bit for bit.

Two facts about the route that the definitions of section 5 rely on were seen in the runs: one
chunk request is usually answered in pieces by both workers (61 of 66 chunks were divided
differently in two runs of the same batch), and the broker answers a resent request id from a
15-minute cache without evaluating, so a repeat run must use new request ids (the client does).

### 4.3 What must hold for a grid answer to equal the per-call answer

| Condition | Why | How it is shown |
|---|---|---|
| The function is pure in its cell arguments | Volatile, state-sensitive (WEEKNUM's registry), reference-reading (CELL, ROW, OFFSET, SUBTOTAL) and environment-reading functions answer differently by position or history | Batches are admitted for scalar-argument functions only; the Touchstone serial registry and the catalogue's parameter classes exclude the rest |
| Arguments are cells holding the exact doubles | A formula literal goes through Excel's decimal parser; a boolean or text literal can coerce differently from a cell | Numbers always travel through Value2 cells and are read back per row. A batch claims cell arguments. Literal forms (`S`, `B` tokens) have no syntax in version 1 (section 3.5) |
| The calculation thread does not matter | Excel's calculation threads could carry different floating-point control state | Measured: 0 of 20,000 BINOM.DIST rows and 0 of 2,000 rows for each of the other six family functions differ between the 4-thread workers and w3; in round 2 two whole chunks of `small-exhaustive` asked with `order=serial` on w3 gave the digests of the 4-thread run. Audit two chunk ranges in serial slices of at most 4,096 on w3 and 32 single calls |
| Row position and neighbours do not matter | Formulas are relative; a shared sheet could leak state | Measured: reversed order and mixed-function requests give the same bits. Touchstone's own leakage check repeats one batch in a hundred reversed on another worker |
| Precision as displayed off, manual calculation, iteration off, General format | These change stored values or results | They are fields of the environment entry and part of the Excel key (section 5.1) |
| A fresh session agrees with a long-running one | State inside one Excel process | Touchstone's daily repeat in a fresh Excel. Round 2: `small-exhaustive` run three times over 41 minutes gave equal digests on all 66 chunks; the hand-run million asked again about two hours after round 1, from another client host and with one chunk in flight instead of four, gave round 1's 16 digests. A client cannot see a worker restart directly; the worker's batch counter in each answer frame (`b`) starts again when its Excel is replaced, and the runner records it. The broker replaces a worker's Excel after 5,000,000 calls (`RECYCLE_CALLS`), so runs of this size cross fresh Excel instances as a matter of course: w1's counter fell from 1,687 to below 700 between the second and the third run, and to 1 before a later run. The third run is therefore a repeat in a fresh Excel |

The run log records this audit for each live run (serial chunks, single calls, differences). A
difference is not averaged away: the function is marked unsafe for grid evaluation, its batch
claims nothing,
and the finding gets a bead.

### 4.4 Scheduling in Excel seconds

Budget at most 60 Excel seconds per function per scheduled visit, charging ramp, capture, confirmations and audits. Use measured worker cost and reserve time for the next request; slow solvers may cover only thousands of rows. Resume partial runs on later visits. Divide serial audits into slices of at most 4,096 rows and reduce them further when the ramp predicts a deadline. Leave broker and worker lifecycles alone. Neither the 75,000/s BINOM.DIST rate nor the 200,000–270,000/s local elementary-function measurement predicts solver cost. Generation stays client-side.

## 5. Running batches on our side, on every platform

### 5.1 Capture identity and storage

One manifest is scoped to one recipe call and one Excel key. Derive run id, length and chunk bounds from the current recipe. A chunk normally holds 65,536 rows, with a shorter final chunk. Frame the following records in canonical index order. Use full 64-digit lowercase SHA-256 for keys and evidence digests.

```text
manifest dnacalc-batch-manifest/1
excel <excel_key>
chunk <chunk_number> <arg_digest> <answer_digest>
listed <chunk_number> <arg_digest> <zero_based_offset> <reasked:0|1> <excel_token>
```

**Excel key.** Hash a canonical UTF-8 JSON object with sorted field names, typed values and no insignificant whitespace. Include every field for every function: `file_version`, `machine`, `cpu_id`, `os`, `compatibility_version`, `precision_as_displayed`, `calculation`, `iteration`, `max_iterations`, `max_change`, `date1904`, `use_system_separators`, `decimal_separator`, `thousands_separator`, `addins_open` and `addins_installed`. Sort set-valued add-in names deterministically and distinguish null, empty and missing. Refuse a capture missing a required observation. Include `user_culture` and the documented `Application.International` settings unconditionally as an explicit unavailable marker until GB.W supplies them; afterwards their values produce a new key. Record effective date order, currency and international separators independently of Application's separator properties. Defer text/date-dependent calls, including numeric inputs returning formatted text, until these fields are available. Worker environment ids identify provenance separately.

**Values.** Encode numbers by all 64 bits, logicals by value, blank and Missing by distinct tags, text by four lowercase hex digits per UTF-16 code unit (including lone surrogates, CR and LF). Preserve all 14 worksheet error identities and raw transport errors including `#UNKNOWN!` and `#CODE<n>`. Arrays carry shape and row-major, recursively framed elements. References carry their complete typed identity. Engine-only `fault:<kind>` values occupy a disjoint namespace and always fail against Excel. Unread transport data stops capture. Preserve UTF-16 through the client and the shared direct CalcValue witness invocation path. Property-test equality of tokens iff `calc_verdict::compare` finds no mismatch on typed values, plus distinct transport errors, shape, signed zeros, NaN payloads and faults. Today the comparator falls through to a kind mismatch even for Missing/Missing or the same Reference. GB.2 must define identity for those two pairs on the shared typed path before asserting the equivalence. Worksheet result admission continues to enforce its own representability rules.

**Digest framing.** For each invocation encode its arity and each argument's Touchstone kind and length-framed value token in order. Hash the stream prefixed by `dnacalc-batch-args/1` and LF. Hash `dnacalc-batch-answers/1`, LF, the argument digest as hex, LF and the length-framed answer tokens in row order. Use unsigned 64-bit big-endian byte lengths/counts for framing. Scope the file to its function; equal inputs and results of aliases can share digest values.

**Authority and edits.** Only the scheduled capture runner writes chunk lines, exclusively from complete Excel replies at one key. Lanes changing `crates/calc-func/src/` never add or edit chunk lines. Publish listed records only from clean master. WIP diffs stay in scratch. Write a complete chunk and its valid listed records atomically; partial, mixed-key or unread replies publish nothing for that chunk. Resume missing chunks only. After recipe edits keep a chunk and its rows only at the same position with the same argument digest and bounds. Normalize by identity: reject conflicting answer digests or Excel values, orphans and out-of-range offsets; upgrade confirmation only from a documented fresh single/serial re-ask. Conflicting evidence is investigated with Excel. Repeats compare existing lines. Prune a fixed listed row once all tracked classes match and its confirmed history is in the Witness Bank.

The append-only `runs.jsonl` lives outside main git at the capture runner, with durable evidence storage. Log run id, commit, host/class, time, keys, range, request ids, worker ids and b counters, timings, stops, audit/re-ask outcomes and listed provenance. Broker receipts establish that a call occurred; only returned Excel values can supply its digest.

### 5.2 Offline verification and location

1. Recompute the argument digest before comparing any answer. Missing or changed chunks are uncaptured.
2. Count differences with listed Excel values. Substitute those values into the engine answer stream and verify its full digest against the captured digest. A match establishes the chunk's count for this class. Also hash original answers at listed offsets to expose wrong-to-wrong changes.
3. If the digest differs, report an unexplained chunk. Compare to a currently verifying build's **substituted** stream under the same key and argument digest, or ask the scheduled runner to capture a fresh comparison. Recheck the resulting stream against the captured digest. Newly located values start at reasked=0. If an old toolchain, CPU/runtime or Excel key is unavailable, retain the unknown scope. A stored commit id alone cannot reproduce an environment.
4. Re-ask each candidate singly with order=serial on w3 under the same key. Only a reproduced value with a confirmed discrepancy sets reasked=1 and permits bank/filing. Keep disagreements in the evidence log. Dense chunks (>4,096 differences) retain their discrepancies in external run evidence, queue confirmations over later visits and report unresolved scope. Sampling can prioritize work but cannot confirm another row.

### 5.3 Platform classes

Key each class by **(numeric backend, CPU family/model, OS C runtime)**. Record stepping, OS/runtime version, browser/wasm engine, flags, profile and source commit with the run. Hard x87 on Family 23 Model 1/glibc (EPYC) and Family 23 Model 96/UCRT (Ryzen) are separate observations. GB.W compares both binomial runs, x87 trig and OS-libm paths on frozen identical inputs before crediting any equivalence, limited to the probed domain. Intel lanes compare parent and candidate on their own machine by `batch diff`; reference counts come from AMD/Windows. Defer non-reference CPU policy. [The test portfolio design](../design/function-test-portfolio.md), section 7, proposes that policy: evidence per class, and Intel rows that differ shown as awaiting an Intel Excel reading.

At the historical EPYC build, software x87 added 57 differences beyond the nine shared in small-exhaustive. Locate against verified substituted streams, re-ask, then separate arithmetic/flush behaviour from transcendental instruction differences before attributing anything to dc-d24r4. Retain an unresolved category when a cause has not been isolated.

Native software replay covers full chunks. The browser fetches manifests over HTTP and checks rotating timed slices including a known differing row. Budget 60 s per browser, with 8 BINOM.DIST chunks as a measured fast-path target; choose smaller windows for inverses. Verify a complete chunk digest only after all its slices run. Record partial coverage separately. Keep the existing debug/perf corpus and full-bank checks.

### 5.4 Comparing two engines: `batch diff`

`batch diff` runs two engine builds over a batch and returns the invocations on which they differ.
It needs no Excel and takes seconds: 1,486,448 rows took 0.4 s per build on eight threads here.
The differing rows, usually tens to hundreds, are then asked of Excel in one request. This is
guide entry 66 as a standing command, and it is the main tool a fix lane gets from this plan: the
question "what does my change alter, and is each altered row closer to Excel" is answered over
millions of invocations for the price of a few hundred Excel calls. The second build is either a
variant behind a test switch or an older commit's `crates/` exported to a scratch folder (done
here for `2859bb3f0`; it built in 44 s).

For a batch that the old build verifies, `batch diff` classifies every changed row without Excel:
a changed row that is not listed is a loss, and Excel's answer for it is the old answer; a changed
listed row is a gain when the new answer equals the listed one. Excel is then asked only as the
re-check the last-bit guide requires, not to find out what happened.

### 5.5 Excel build changes

For a new key capture a rotating 5% chunk sample. If it agrees, publish the old verified key plus the new key's sampled extent and skip the full repeat. A changed chunk gets a budgeted investigation. Reconstruct an older stream only when a build still verifies it after substitution; otherwise report digest drift with unknown differing rows. Keep both keys and re-ask any proposed bank row. Old evidence remains attached to its original key.

### 5.6 Reproduction checks

Exercise a planted change beside a listed row, a forged substitution, two incompatible values for one identity, an interrupted chunk, an offset rendered stale by a recipe edit, and a repeat with a fresh request id. The historical n=64 to 65 edit preserved the first 65 chunks and changed the final one. Require independent input verification and live capture authority even when two builds happen to agree.

## 6. Accounting

### 6.1 Three numbers that are never added

| Number | Unit | Says |
|---|---|---|
| Corpus headline | Formula cells in real workbooks | What the product does on real files; refused counts as failed |
| Function bank | Witness rows, each kept for a reason | Named single calls: edges, representatives, every row that ever differed |
| Generator batches | Invocations in batches | Volume: enumerated sets checked bit for bit, with their discrepancies |

### 6.2 What is shown

Per function, in a committed `crates/calc-func/batch-status.tsv` that feeds the Function Bank page
and `/status` the way `witness-status.tsv` and `fuzz-status.tsv` do today:

```
BINOM.DIST   generator batches   Excel 16.0.20625.20142 on Ryzen 7 4800H   engine 7c50f128a, hard x87 on AMD EPYC
  small-exhaustive   4,294,290   exhaustive: every n <= 64, every k <= n, every 3-decimal p, both modes     9 discrepancies (cluster A)
  small-p-decimal    1,486,448   exhaustive: p = j * 10^-6 for j 1..488, n 1..256, six k, both modes          0 discrepancies
  dyadic-p           3,122,150   exhaustive: p = j/1024, n 1..256, six k, both modes                          2 discrepancies (cluster B)
  uniform-control    1,000,000   sampled: n uniform 1..3,999, k uniform 0..n, p uniform, both modes           0 discrepancies
  ...
  total: 11.8 million distinct invocations in 6 batches, 307 distinct discrepancies in 3 open clusters; 5 past fixes detected
  other classes at 7c50f128a: software x87 66 in small-exhaustive (native, all chunks); browsers and hard x87 on Intel not yet run
```

These historical lines describe the Linux EPYC alone. The Windows runner publishes its own measured counts. The total counts the six BINOM.DIST runs of
the preview, of which `large-n-sampled` is the first million only. The Function Bank gets one
block per function with these lines, and `/status` gets one metric: total distinct invocations,
total distinct discrepancies, functions with at least one batch. Discrepancies are always shown
as a count beside the total, never folded into a rate that rounds to 100%.

### 6.3 What a batch claims and what it does not

A batch claims: for each of these N invocations, which anyone can re-create from the recipe and
an index, our engine at the named commit on the named platform class returned exactly the bits
that Excel of the named build on the named CPU returned from cell arguments, except the D listed.

A batch does not claim: anything about inputs outside its axes; anything about another Excel
build or CPU; anything about literal, reference, array or text forms of the arguments unless the
recipe enumerates them; anything about the function inside a workbook (the corpus measures that);
or any share of the input space.

Five rules keep a large number from standing in for coverage:

1. The claim line travels with the count everywhere the count is shown.
2. A batch is labelled exhaustive (over a named finite set) or sampled (from a named
   distribution). For a sampled batch with no discrepancy the detail view may state the bound
   that follows, "miss rate under this distribution below 3/N at 95%", and nothing stronger.
3. The quality measure of a function's generator set is detection power (sections 8.2 and 9.4): how many of
   the function's past defects the batches rediscover. It is shown beside the totals.
4. Where kernels carry trace markers, the batch report lists invocations per route and names the
   routes no batch reached. That list, not a percentage, is the coverage statement. Its reader is
   the lane writing generators, and it decides where the next generator goes.
5. Counts are of distinct invocations and distinct discrepancies, with the number of open
   clusters beside them. A draft of `p-edges` had 972,918 rows and 865,654 distinct invocations,
   and its 528 discrepancy rows were 269 invocations in two clusters.

### 6.4 What a lane measures and quotes at close

GB.8 writes the batch line and shows it; a lane quotes what the tools print, never a rate:

- `cargo xtask fuzz batch run <recipe> --batch B --func F --out-dir DIR --verify-only --status`
  verifies a capture offline and writes its line in `crates/calc-func/batch-status.tsv`, keyed by
  function, batch and platform class, from a clean calc-func checkout only: invocations and
  distinct invocations, discrepancies (listed rows) and distinct discrepancies with the number
  re-asked singly and serially, chunks captured of the total and `complete` or `partial`, the
  Excel key, the verifying engine's platform class and commit, and the claim. A chunk the engine
  does not verify writes no line. `open_clusters` stays `-` until the bank's clustering (GB.5)
  records them.
- At close a lane quotes, per batch, that line: "4,294,290 invocations, 4,294,290 distinct, 9
  distinct discrepancies (9 re-asked), 66 of 66 chunks, Excel key 00851215b6f4..., hard x87 on
  AMD-23-96 at 7c50f128a, exhaustive: every n <= 64, ...". The claim travels with the count.
- The Function Bank and `/status` count only lines of the reference class (hard x87 on Excel's
  Ryzen); a line verified on another class is listed apart (Intel: "await an Intel Excel
  reading"; soft-amd: "differ from the reference"). A line whose engine commit predates a change
  to `crates/calc-func/src` or `crates/calc-value/src` is shown as stale, with the number of such
  commits, and is verified again before it is quoted.
- The corpus headline and the bank keep their denominators (section 6.1); the batch counts are
  never added to them.

## 7. Diamonds

A discrepancy found by a batch follows one path. Steps 1 to 4 are automatic.

1. **Re-ask** each row singly and serially as in section 5.2. Record a flake or a pending confirmation independently of a confirmed diamond.
2. **Classify** by the actual backend, CPU family/model and OS C runtime (section 5.3). Protect every confirmed difference in its applicable class. Keep reference classification pending for EPYC-only observations until the Windows probes run.
3. **Bank row and cluster.** The diamond is written as a discrepancy row in the existing
   `dnacalc-witness-set/1` form, keyed by function, argument bits and Excel build and carrying the
   locator `gb:<run id>:<index>`, harvested by the existing path, and listed in the manifest. The
   existing cluster key (kind, severity bucket,
   feature signature) gains three parts: the platform classification, the route mask where the
   kernel has trace markers, and the stratum of each axis the diamond sits in. One cluster is one
   bead through the sweep's existing filing and dedupe path. Never one bead per diamond. Each
   cluster's representative is pinned in `tests/witnesses/fuzz_representatives/` as today, which
   stays the per-commit lock on native and wasm.
4. **Explore the neighbourhood.** For each cluster's representatives the runner hands a
   patient-zero file to the tools that exist:
   - ulp walks per axis (integer axes step by 1) to learn which arguments the difference depends
     on and whether it has a period;
   - edge bisection along each axis from the diamond to the nearest matching invocation, to find
     the frontier of the differing region;
   - regime clustering by our own code path (route mask, iteration count);
   - a dense sample of the region's bounding box, to learn whether four odd rows are a sample of
     nine hundred (guide entry 57).
   The result is a short report (sensitive axes, frontier positions, routes, miss rate in the
   region) and a **diamond recipe**: a batch of a few thousand to a few hundred thousand
   invocations that covers the region and its edges. Appendix C is such a report made by hand
   for the first cluster: three requests, 27,197 calls, under a second of Excel each, and it
   turned nine odd rows into "one probability, one edge of `k`, 92 of 512 values of `n`".
5. **Bead and fix.** The cluster bead carries the report and the diamond recipe. The fix follows
   the playbook (Carbon round where the rule is not obvious, frozen discriminators, failing-first
   tests) and the landing rule, with `batch diff` (section 5.4) to show what each candidate
   changes.
6. **Close.** A cluster closes when its diamond recipe runs live with no discrepancy, the
   function's batches verify offline with every lost row listed and owned, and the sibling batches
   of step 7 have run. The diamond recipe stays as a standing batch: its cost is a few lines and a
   few digests.
7. **Teach the siblings.** The rule a fix teaches is written as a **lesson**: a recipe template
   with the function abstracted, keyed by argument kind (probability, count, rate, date serial)
   or by kernel helper (`bratio`, `atanh_tail`, `excel_exp_running`), with the origin bead named.
   The first lesson is measured: "a probability below 2^-12 whose complement sits on an
   extended-precision midpoint: decimal-typed, log-sampled, and constructed on the midpoints",
   origin dc-j9k.76; the three forms detect 78, 10 and 39,614 rows per million. The constructed
   form is the one to write whenever the rule is understood. Others wait in the
   last-bit guide: intermediates that cross `DBL_MIN` and come back (entries 32 and 34); integer
   limits near 2^16 and 2^31 (entry 36); extended-precision products on a binary64 tie
   (entry 64). The planner instantiates
   each lesson for every function it applies to, found as patient-zero finds siblings today
   (`kernel_file` and `family` in `order.tsv`, argument kinds from the specs). The same edge goes
   into the hint file so the steered fuzzer knows it too. This is how a case found in one function
   is looked for in the others, now and in every later run.

   Round 2 saw it work twice without the planner. The dc-j9k.76 lesson written for NEGBINOM.DIST
   found 24 discrepancies at the lesson's own probability (appendix D, cluster F). And the
   BINOM.DIST.RANGE exhaustive batch met cluster A through the sibling function, 121 rows, before
   anyone had looked. Five lessons are now measured against the fix or cluster they come from:
   the complement of a small probability (dc-j9k.76), a probability exactly at a typed threshold
   with the count on the edge (appendix C), a complement that rounds to 1 (dc-5ne91), the 32-bit
   trial limit (dc-j9k.446), and near the mode at large counts (dc-urnlv).

## 8. Process structure

### 8.1 Who does the work

Recipe authors run `expand --check`. Fix lanes use same-host `batch diff` and offline verification, recording candidate gains, losses and unresolved chunks. They send candidate recipes and locators to the scheduled capture runner. Only that runner publishes Excel chunk lines. Keepers verify offline nightly. The runner audits a rotating random 0.5% of chunks, capped at 60 Excel seconds per function per visit, logging sampled and deferred counts. See sections 4 and 5 for new builds, grid audits and re-asks.

### 8.2 Witness retention

Apply [the witness bank tiers](../design/witness-bank-tiers.md). Active protects signed zeros, subnormals, infinities and NaN payloads, DBL_MAX and neighbours, the ±2^53 edges, typed input routes (including literal, omitted, array, range and reference cases), spill selections, function-specific boundaries, conflicts and historical discrepancies. Preserve unresolved obligations. Keep monthly and pre-release full-bank replay and replay after relevant kernel, environment or transport changes.

Before considering ordinary rows for Archive, freeze the eligible function, historical/held-out fixes, recipes, baseline, detection criterion and threshold in writing. Measure that pre-declared detection power, record missed cases and losses, and require zero open clusters plus the tier policy's two exact full replays at least 30 days apart with no intervening loss. Check immutable restoration and owner adoption. A retrospectively aimed recipe is a regression test. Every former mismatch remains protected. Section 9.4 measures historical sensitivity only.

Owner direction 2026-12-06 (dc-fxtnv): rows leave routine replay only through [the per-function test portfolio](../design/function-test-portfolio.md), section 5, which adds a curated canary file per function, a range condition and a replay over the function's own history to the conditions above.

### 8.3 Using the results

The existing witness harvest and sweep deduplication own bank rows and root-cause beads. The Function Bank and status pages read class-specific `batch-status.tsv`. Location and confirmation evidence stays available to fix lanes through the run log. A fix close note cites the standing diamond and sibling recipes, same-host gains/losses, final reference counts and remaining owners.

## 9. The pilot: the binomial family

### 9.1 Generators

All seven functions share `crates/calc-func/src/ported/discrete_dist.rs`. The counts below are per
function and are computed from the axes; a recipe file of about 150 lines holds the whole family.

**BINOM.DIST and BINOMDIST** (arguments `k, n, p, cum`):

| Batch | Axes | Invocations |
|---|---|---:|
| small-exhaustive | `n` 0..64, `k` 0..n (2,145 pairs), `p` 0.000..1.000 step 0.001, both modes | 4,294,290 |
| dyadic-p | `n` 1..256, `k` in {0, 1, n/4, n/2, n-1, n}, `p = j/1024` for j 0..1024, both modes | 3,122,150 |
| small-p-decimal | `p = j * 10^-6` for j 1..488, `n` 1..256, the same six `k`, both modes (the dc-j9k.76 lesson) | 1,486,448 |
| large-n-sampled | `n` log-uniform 2^7..2^31, `k` within 64 of the mode, `p` uniform 53-bit, both modes | 4,000,000 |
| p-edges | `p` in ulp walks of ±64 around 0.1, 0.5, 0.9, 2^-12, 2^-52, 2^-53, the smallest normal, 1 - 2^-53 and 1 (about 1,100 values); 72 values of `n`; 6 positions of `k`; both modes | about 1,000,000 |
| truncation-and-errors | Non-integer `k` and `n` one ulp either side of integers, negatives, `k = n + 1`, `n` around 2^31 - 1, `p` one ulp outside [0, 1] | about 200,000 |
| uniform-control | `n` uniform 1..3,999, `k` uniform 0..n, `p` uniform, both modes (the distribution of the hand-run batch; the rows come from the counter generator and will not be the same rows) | 1,000,000 |
| **Total per function** | | **about 15.1 million** |

**BINOM.INV and CRITBINOM** (arguments `n, p, alpha`):

| Batch | Axes | Invocations |
|---|---|---:|
| small-exhaustive | `n` 1..32, `p` 0.01..0.99 step 0.01, `alpha` 0.001..0.999 step 0.001 | 3,164,832 |
| exact-steps | `p = 1/2`, `n` 1..16, `alpha = j/2^n` for every j (the exact cumulative steps), each with -1, 0, +1 ulp | 393,258 |
| small-p-decimal | `p = j * 10^-6` for j 1..488, 16 values of `n`, `alpha` 0.01..0.99 step 0.01 | 772,992 |
| sampled | `n` log-uniform 64..4096, `p` uniform, `alpha` uniform and log-uniform toward 0 and 1 | 2,000,000 |
| edges-and-errors | `alpha` and `p` at 0, 1 and one ulp inside; `n = 0`; non-integer `n` | about 100,000 |
| **Total per function** | | **about 6.4 million** |

Round 1 kept `n` at or below 4,096 until a cost ramp had been run. Round 2 ran it (section 4.2):
neither Excel's cost nor ours grows with `n`, so the sampled batch takes `n` log-uniform in
[2^6, 2^31).

**BINOM.DIST.RANGE** (`n, p, s, [s2]`): every `0 <= s <= s2 <= n` for `n` 1..40 (12,340 triples)
times `p` 0.00..1.00 step 0.01 gives 1,246,340; the three-argument form adds 86,860; a sampled
batch adds 1,000,000. About 2.3 million.

**NEGBINOM.DIST and NEGBINOMDIST** (`f, s, p, [cum]`): `f` 0..64, `s` 1..64, `p` 0.005..1.000 step
0.005, both modes gives 1,664,000 (832,000 for NEGBINOMDIST, which has no mode); a sampled batch
of 2,000,000; edges about 100,000. About 3.8 million and 2.9 million.

The pilot total is about 52 million invocations in 33 (batch, function) runs. The constructed
form of the complement lesson (1,000,000 invocations per function, section 2.1) joins all seven
functions when lessons are instantiated (milestone 10); it is not in these totals. Round 2 wrote
it as a recipe (`binom.dist/complement-midpoint`) and ran it for BINOM.DIST: 1,000,000 invocations,
0 discrepancies at today's master.

**Batches added in round 2**, each written as a recipe in `~/codex-runs/fsf2/w/gen/recipes/` and
run (sections 9.4 and 9.5): `binom.dist/complement-midpoint` (1,000,000),
`binom.dist.range/small-p-decimal` (274,744) and its three-argument form (1,046,272),
`binom.dist.range/complement-one` (31,992), `binom.dist.range/trial-limit` (136),
`binom.inv/complement-boundary` (200,000), `binom.inv/trial-limit` (138),
`negbinom.dist/small-p-decimal` (257,664) and `negbinom.dist/large-near-mode` (1,000,000). The
sampled batches the tables above give without axes were written with these: BINOM.DIST.RANGE
(1,000,000), NEGBINOM.DIST (1,000,000) and BINOM.INV (200,000, `n` below 4,096). Still to write
in milestone 7: `truncation-and-errors`, `edges-and-errors`, `p-edges` without repeats, and the
boundary batch for the inverse functions.

Three of these functions have open work today (BINOM.DIST.RANGE tail rows under dc-7me49,
NEGBINOM.DIST under dc-j9k.821, BINOM.DIST masses under dc-ymjf.2.25), and the hand-run batch has
turned out to hold no engine row at all (section 2.1). The preview of section 9.5 shows what the
pilot will find before any fix: seven clusters.

### 9.2 Time per run

| Side | Rate | Pilot total (52 million) | Basis |
|---|---|---|---|
| Excel through Touchstone, from Linux | BINOM.DIST 75,000 per second in 62,500-call chunks; 20,000-call requests: BINOMDIST 27,000, BINOM.DIST.RANGE 32,000, NEGBINOM.DIST 38,000, NEGBINOMDIST 40,000, CRITBINOM 17,000, BINOM.INV 13,000 | About half an hour | Measured, section 10 |
| Our engine, hard x87, release, 8 threads | 1,640,000 per second (307,000 on one thread) | Under a minute if the other functions cost what BINOM.DIST costs; BINOM.INV will cost more | Measured for BINOM.DIST on dna-koderbot at load above 20 |
| Our engine, software x87, release, 8 threads | 246,000 per second (39,000 on one thread) | About 4 minutes on the same assumption | Measured |
| Our engine, unoptimised, 8 threads | 141,000 per second (28,000 on one thread) | About 6 minutes on the same assumption | Measured |
| wasm in a browser, release build | 15,000 to 20,000 per second in Chromium and Firefox (3.3 to 4.3 s a chunk); 3,700 to 6,200 with the dev profile | 8 chunks per browser in 60 s | Measured in round 2 |
| Our engine on the AMD EPYC host (load 15 to 30) | BINOM.DIST: 123,000 to 144,000 per second on one thread, 445,000 to 732,000 on 8; software x87 83,000 on 8. BINOM.INV: 4,060 on one thread and 16,500 to 21,600 on 8 for `n` uniform in 1..2,000 and for `n` log-uniform up to 2^31 alike; 367,000 on 8 threads for `n` up to 32 | BINOM.INV's `small-exhaustive` took 8.6 s on 8 threads; a sampled 2 million at larger `n` take about two minutes on 8 | Measured in round 2. For BINOM.INV one engine thread is slower than Excel's route (about 9,000 to 12,700 per second) |

On eight threads the engine is about twenty times faster than the Excel route for BINOM.DIST
(six to ten times on the loaded AMD host), so offline verification and `batch diff` are cheap
enough to run whenever a kernel changes. The inverse functions are the exception: our BINOM.INV
is a bisection over the cumulative and costs about 0.25 ms a call, more than Excel's 0.1 ms.

### 9.3 Pilot acceptance

Run the seven functions across the finite grids, controls and designed boundaries in section 9.1, in visits budgeted by Excel seconds. Record at least 25.2 million invocations across the family and millions per function, with distinct counts and actual seconds for each. Reuse the original preview's inputs when comparing historical counts: the reviewed loguniform generator changes sampled inputs. Record current and historical engine commits separately.

Trace each of the seven preview clusters A–G from exact arguments through single/serial re-ask, witness harvest, representative, root-cause bead and live diamond recipe. Account for already-fixed rows at their historical build. Close at least one cluster with its neighbourhood and siblings rechecked, and confirm a lesson-derived defect outside `discrete_dist.rs`. Report unresolved rows/classes as such. The per-host runs, two serial audit ranges (slices ≤4,096), 32 singles, repeat digests, storage check and prospective coverage measure support those claims.

### 9.4 Detection power, measured for twelve past fixes

Round 2 took the twelve commits of the last ten days that change the binomial kernels or the
incomplete beta under them, exported the three calculation crates before and after each
(23 distinct builds, 47 to 91 s each), and ran both engines over the pilot batches as the
reference model expands them (14 runs, 20.6 million invocations; BINOM.INV's `small-exhaustive`,
3.2 million of them, only for the first fix). This is `batch diff` by hand. Excel was then asked a
sample of at most
200 differing invocations per batch: a **gain** is an invocation where Excel equals the engine
after the fix, a **loss** one where it equals the engine before, and the rest are wrong on both
sides. All of it ran with hard x87 on the AMD host (section 10, rows 36 to 38).

| Fix | What it changed | Differing invocations in the plan's batches | Excel on the sample | Generator written in round 2 |
|---|---|---|---|---|
| `db99120f6` dc-j9k.76 | The stored x87 complement in the distribution and the inverse | 116, all in BINOM.DIST `small-p-decimal` | 116 gains | `binom.dist/complement-midpoint`, the constructed lesson as a recipe: 33,816 in 1,000,000; 200 of 200 asked are gains. The inverse side: 0 differing invocations in five BINOM.INV batches written as recipes (4.7 million invocations), and 134 of 402 in a boundary batch drafted from our own forward answers, all 134 gains (last point below) |
| `27e45e320` dc-j9k.763 | BINOM.DIST.RANGE's complement through x87 | **0** | | `binom.dist.range/small-p-decimal` 154 of 274,744 and its three-argument form 247 of 1,046,272: 354 of 354 asked are gains |
| `ea5d387d9` dc-j9k.763 | The tail underflow rules | 5,045 in five batches (`dyadic-p` 1,815, `small-p-decimal` 2,107, `p-edges` 915, RANGE `sampled` 194, `uniform-control` 14) | 806 gains, 2 wrong on both sides, of 808 | |
| `48540c9ee` dc-j9k.763 | BINOM.DIST.RANGE from 1 as -EXPM1 | 40 (RANGE `sampled` 10, `small-exhaustive` 30) | 40 gains | RANGE `small-p-decimal`: 24,229 |
| `1cfd0d99d` dc-j9k.763 | The step before it (q^n near 1) | 70 | 31 gains, 8 losses, 31 wrong on both sides | RANGE `small-p-decimal`: 60,932 |
| `2a7f56825` dc-urnlv | The first asymptotic beta correction, made for NEGBINOM.DIST | 75, all in BINOM.DIST `large-n-sampled`; **0 in the NEGBINOM.DIST batches** | 44 gains, 31 losses | `negbinom.dist/large-near-mode`: 99 in 1,000,000; 65 gains, 34 losses |
| `79ef88b08` dc-7me49 | The first asymptotic beta coefficient | 26 in `large-n-sampled` | 22 gains, 4 losses | `negbinom.dist/large-near-mode`: 32; 28 gains, 4 losses |
| `f03c2b5c5` dc-5ne91 | Zero for a range above zero when the complement is 1 | **0** | | `binom.dist.range/complement-one` (`p` within 64 doubles of 2^-52 to 2^-55): 11,352 of 31,992; 200 of 200 asked are gains |
| `9f6920298` dc-7me49 | The unit-shape bgrat seed | 3 in `uniform-control` | 3 gains | |
| `962f419a3` dc-j9k.447 | BINOM.DIST.RANGE as a difference of two upper tails | 606,891 (RANGE `sampled` 357,272, `small-exhaustive` 249,619) | 387 gains, 13 wrong on both sides, of 400 | |
| `0c4cd68bb` dc-j9k.446 | The trial-count limit of BINOM.DIST.RANGE | **0** | | `binom.dist.range/trial-limit` (`n` from 2^31 - 8 to 2^31 + 8): 80 of 136; 80 gains |
| `f18cfe77b` dc-ztvv.26.129 | BINOM.INV's search, bounded | 0 values differ | | `binom.inv/trial-limit`: the engine before the fix does not finish 138 invocations in 40 s; after it they take under 0.1 s. A watched child process turns a cost defect into a detection |

What this says:

- **Eight of the twelve fixes change at least one invocation of the batches section 9.1 planned;
  four change none.** Three of the four needed a batch aimed at one edge (a probability below
  2^-12, a complement that rounds to 1, the 32-bit trial limit), and each such batch was a few
  lines and found the fix at once. The fourth is a cost fix: it changes no value, and the watch
  on the trial-limit batch of BINOM.INV is what sees it. The edge batches of section 9.1 that had no axes yet
  (`truncation-and-errors`, `edges-and-errors`) are therefore not optional.
- **A fix can show in a sibling and not in its own function.** The NEGBINOM.DIST
  fix changed 75 invocations of BINOM.DIST and none of NEGBINOM.DIST's two batches, because only
  the binomial batch sampled near the mode at large counts. Lessons are designs ("near the mode at
  large counts"), and every sibling gets every design.
- **Fixes lose rows, and nobody saw it.** Three of the twelve had losses in the sample: 8 for
  `1cfd0d99d`, 31 and 4 in BINOM.DIST for `2a7f56825` and `79ef88b08`, and 34 and 4 more in the
  new NEGBINOM.DIST batch. None of the 101 BINOM.DIST invocations those two fixes changed is a
  discrepancy at today's master, so later commits repaired the 35 losses; the lanes that landed
  the fixes had no row that could show them. This is the use of `batch diff` that section 5.4
  promises, seen on real history.
- **Inverse boundaries.** A round-2 scratch experiment found 134 gains on 402 inverse invocations centred on engine-derived forward outputs. A random forward control gave one gain in 53,355 inverse invocations. These boundary sets live only in ephemeral `batch diff` scratch and never become committed lists, hashes of answers as inputs, or recipe centres. Commit algebraic steps (for example dyadic cumulative boundaries at p=1/2) with at most 256 explicit algebraic edges. Use observations to distinguish frozen numerical hypotheses under the last-bit guide.

### 9.5 A preview of the pilot

So that the pilot's size is known before its lane starts, round 2 ran the expanded batches live
once, for the newer function names only, with the engine at `7c50f128a` and hard x87 on the AMD
host (section 10, rows 39 and 40). Nothing was banked; the discrepancy rows are in
`~/codex-runs/fsf2/w/disc-pv-*.jsonl`, and appendix D describes the clusters.

| Run | Invocations | Excel's rate per second | Discrepancies |
|---|---:|---:|---:|
| BINOM.DIST `small-exhaustive` | 4,294,290 | 74,500 | 9 |
| BINOM.DIST `dyadic-p` | 3,122,150 | 47,500 | 2 |
| BINOM.DIST `small-p-decimal` | 1,486,448 | 58,500 | 0 |
| BINOM.DIST `large-n-sampled`, first 1,000,000 | 1,000,000 | 42,200 | 27 |
| BINOM.DIST `p-edges` (865,654 distinct invocations) | 972,918 | 69,100 | 528 (269 distinct) |
| BINOM.DIST `uniform-control` | 1,000,000 | 43,900 | 0 |
| BINOM.DIST.RANGE `small-exhaustive` | 1,246,340 | 54,100 | 138 |
| BINOM.DIST.RANGE `small-exhaustive-3` | 86,860 | 45,400 | 0 |
| BINOM.DIST.RANGE `sampled` | 1,000,000 | 33,200 | 80 |
| NEGBINOM.DIST `small-exhaustive` | 1,664,000 | 74,300 | 0 |
| NEGBINOM.DIST `sampled` | 1,000,000 | 84,200 | 0 |
| BINOM.INV `exact-steps` | 393,258 | 62,300 | 0 |
| BINOM.INV `sampled` | 200,000 | 25,400 | 0 |
| BINOM.INV `small-exhaustive` | 3,164,832 | 78,200 | 0 |
| **Fourteen runs** | **20,631,096** | | **784** |

The generators written in round 2 were run live in the same way: 4,583,938 invocations in ten
runs. Eight have no discrepancy (`binom.dist/complement-midpoint` 1,000,000, the BINOM.INV
batches `complement-boundary`, `small-p-decimal` and `trial-limit`, and the four new
BINOM.DIST.RANGE batches). Two have: `negbinom.dist/small-p-decimal` 24 in 257,664 and
`negbinom.dist/large-near-mode` 17 in 1,000,000. The first is the dc-j9k.76 lesson applied to a
sibling: all 24 are NEGBINOM.DIST masses at `p = 0.000222`, the one probability in 488 at which
BINOM.DIST had its complement midpoint before that fix. The lesson found a cluster in a function
nobody was looking at, at exactly the probability it was written from.

The legacy names were run on the two largest exhaustive batches with the digest header of the
newer names: BINOMDIST gives all 66 of BINOM.DIST's digests (4,294,290 invocations) and CRITBINOM
all 49 of BINOM.INV's (3,164,832). In Excel the two names of each pair answer alike on every one
of these invocations. Our engine does too: the same 9 rows for BINOMDIST, none for CRITBINOM. A
legacy name's run therefore costs Excel time but, where its chunk lines equal the newer name's,
no second investigation.

The rates are lower than the 75,000 of a free client because the detection runs were using this
host's processors at the same time. With the round-2 generators the preview is 25.2 million
invocations and 825 discrepancy rows in seven clusters (appendix D), four of them on one edge: the
count one below the number of trials. The steered fuzzer's own report for BINOM.DIST the day
before was 5,000 of 5,000 matched, and the bank's was 71,359 of 71,359.

## 10. Measurements

### 10.1 Round 1

All on 2026-12-05 and 2026-12-06 from dna-koderbot (Intel Haswell under KVM, 16 CPUs, load 20 to
32) through
`~/.excel-service/excel.sock`, against Excel 16.0.20625.20142 on GOVERT-OMEN (Ryzen 7 4800H). The
scripts are throwaway Python in `~/codex-runs/fsf1/w/`; the engine probe is a standalone cargo
project there (`batchprobe`, 60 lines, a path dependency on this clone's `crates/calc-func`,
calling `calc_func::invoke` with `NumericMode::Fast`). Only digests, counts and discrepancy rows
were kept. About 4.1 million Excel calls were made in all, at bulk priority.

| # | Question | Command | Result |
|---|---|---|---|
| 1 | Bulk rate for BINOM.DIST | `python3 m2.py 10000`, `100000`, `250000` | 10,000 calls in 0.97 s; 100,000 in 1.57 s; 250,000 in 3.85 s (65,000 per second); w1 and w2 shared the work |
| 2 | Rate at a million, and do digests repeat | `python3 m5.py run1`, `python3 m5.py run2` | 1,000,000 calls as 16 requests of 62,500, four in flight: 13.25 s and 13.30 s (75,000 per second). 16 of 16 chunk digests identical. Request JSON 76 MB, answers 16 MB of hex |
| 3 | Is the grid answer the per-call answer | `python3 m3.py` (20,000 calls) | Repeat: 0 of 20,000 differ. Reversed row order: 0. `order=serial` on w3 with multithreaded calculation off: 0. 300 of the calls asked one per request: 0 (75 s, 4 calls per second). 2,000 of them as one-call groups mixed with GAMMALN rows: 0 |
| 4 | Cost of the rest of the family | `python3 m4.py 20000 2000` (20,000 calls each, `n` below 2,000) | BINOM.INV 12,700 per second; CRITBINOM 16,800; BINOM.DIST.RANGE 31,900; NEGBINOM.DIST 38,300; NEGBINOMDIST 40,000; BINOMDIST 27,400 |
| 5 | What the steered generator produces | `cargo xtask fuzz --func BINOM.DIST --dry-run --budget 50000 --round-size 25000 --frontiers 0 --fractal-depth 0 --max-textures 0 --out <dir>` | 50,000 cases in 5.5 s once built. Predictions: 35,074 `#NUM!`, 14,202 numbers, 724 other errors |
| 6 | Engine against Excel on the million rows of #2 | `python3 m6.py batchprobe/target/release/batchprobe now` | 12 discrepancies in 8 of 16 chunks; third Excel run, digests again 16 of 16. Engine: 3.26 s on one thread, 0.61 s on 8 |
| 7 | Offline verification from digests | inline script (M7) over `ours-now.txt`, `ours-soft.txt`, `m5-run1.json` | Hard x87: 8 of 16 digests as is, 16 of 16 with the 12 listed rows replaced. Software x87: 10 of 16 as is, 15 of 16 with replacement; failing chunk 9 holds its own row 600766 |
| 8 | Software x87 against hard x87 | `cargo build --release --features soft` on the probe, then the same rows | 8 of 1,000,000 rows differ between the backends. Of the 12 discrepancies the software x87 equals Excel on 7. Rates: 25.4 s on one thread, 4.07 s on 8 |
| 9 | Would the batch have caught the last fix | `git archive 2859bb3f0 Cargo.toml Cargo.lock crates/calc-value crates/calc-catalogue crates/calc-func`, probe built against it, same rows (M8) | The engine before dc-j9k.76 gives the same 12 discrepancies: the fix changes 0 of the million rows |
| 10 | Does a designed batch catch it | `python3 m9.py` | `p = j * 10^-6`: 116 of 1,486,448 rows differ between the engines, all at `p = 0.000222` in mass mode; Excel asked those 116: all equal the fixed engine. `p` log-uniform in [2^-40, 2^-11): 10 of 1,000,000 differ; Excel: 10 of 10 equal the fixed engine |
| 11 | Do the discrepancies repeat | inline script (M10): 13 single calls and one serial request | 13 of 13 rows repeat singly and in serial order |
| 12 | Unoptimised against release | `cargo build` on the probe, the rows of #2 and the sampled rows of #10 | Identical output on 2,000,000 rows. 35.5 s on one thread, 7.1 s on 8 |
| 13 | Where the workers run | Environment entries from the service hello | One machine, one CPU model, three workers as described in section 4.1 |
| 14 | Is the probe's direct `invoke` the application's route | inline script (M11): the probe over the all-numeric cases of #5, against the predictions the fuzzer made through the witness call path | 27,655 cases (4,017 numbers, 23,638 `#NUM!`): 0 differences |
| 15 | Grid against serial for the rest of the family | `python3 m12.py` (2,000 rows per function, bulk on w1 and w2 against `order=serial` on w3) | 0 differences for BINOMDIST, BINOM.INV, CRITBINOM, BINOM.DIST.RANGE, NEGBINOM.DIST and NEGBINOMDIST |
| 16 | Does index addressing work as specified | `python3 gen1_check.py` (the model of section 3.3) | Nine recipes: lengths as quoted; `at(i)` equals nested loops; `small-p-decimal` equals the measured rows byte for byte |
| 17 | The complement lesson, constructed | `python3 m13.py` | 39,614 of 1,000,000 rows differ between the engines before and after dc-j9k.76 (39,537 masses, 77 cumulative); Excel asked 300 of them: 300 equal the fixed engine |
| 18 | What the steered fuzzer says about the same function | `cargo xtask fuzz --func BINOM.DIST --seed 20261205 --budget 5000 --min-budget 5000 --round-size 5000 --batch 5000 --in-flight 4 --frontiers 0 --fractal-depth 0 --max-textures 0 --dry-rounds 9 --out <dir>` (live) | 5,000 of 5,000 matched, 0 clusters; 1,440 numbers and 3,560 error cases; 0.97 s of Excel, 5,167 calls per second |
| 19 | Is the Excel rate the function's cost or the transport's | `python3 m2.py 250000 MAX`, `python3 m2.py 250000 BINOM.DIST` | MAX over the same four arguments: 3.47 s. BINOM.DIST: 2.94 s (3.85 s earlier), with the same digest as the first 250,000-call run |

### 10.2 Round 2

All on 2026-12-06 (local time; 2026-12-05 23:05 UTC onward) from dna-firehorse (AMD EPYC, Family 23
Model 1, 16 CPUs under KVM, load 15 to 30 from other lanes) through `~/.excel-service/excel.sock`,
against the same Excel: 16.0.20625.20142 on GOVERT-OMEN, environment `00851215b6f4` for w1 and w2
and `39fb1b4d1cf4` for w3. The prototypes are in `~/codex-runs/fsf2/w/`. The engine is a pinned
export of `7c50f128a` (`eng-head`), called by `batchprobe2` (round 1's probe plus a built-in
`small-exhaustive` generator, a SHA-256 and the offline check), built with `CARGO_BUILD_JOBS=4`
in its own target folder. Only digests, counts and discrepancy rows were kept.

| # | Question | Command | Result |
|---|---|---|---|
| 20 | Do the Intel-only rows disappear on AMD | `batchprobe2 m5check rows-m5.bin m5-run1-digests.txt m5-listed.txt` (hard x87, release) | 16 of 16 of Excel's round-1 digests reproduced as they are; 0 of the 13 listed rows differ from Excel. 0 discrepancies in the million. 144,000 rows per second on one thread, 732,000 on 8 |
| 21 | Is that the CPU or a changed engine | the same with `--features soft`; `git diff --stat 27a49f1e0 7c50f128a -- crates/calc-func/src crates/calc-value/src` | The software x87 differs from AMD hardware on 6 rows, by -830, -47, +1, +5, +617 and -979 ulp: round 1's numbers. The source diff touches `random.rs`, `ets.rs` and `special_dist_family.rs` only |
| 22 | Can the Windows binary be built from Linux | `cargo xwin build --release --target x86_64-pc-windows-msvc` | Built in 72 s, 4.6 MB. Not run: it needs the Windows machine |
| 23 | `small-exhaustive` end to end | `batchprobe2 gen se se-rust.bin`; a numpy version of the recipe; `batchprobe2 eval BINOM.DIST nnnb ...`; `python3 se_run.py se1 ...` | The Rust and numpy generators give the same 137,417,280 bytes. Excel: 4,294,290 calls in 57.6 s (74,500 per second), 66 chunks, 4,294,226 numbers and 64 `#NUM!`. Engine: 9.6 s on 8 threads, 35.0 s on one (122,700 per second), same output. 9 discrepancies in 8 chunks |
| 24 | Do the digests repeat | `python3 se_run.py se2 ...` five minutes later | 66 of 66 digests equal. 61 chunks were divided differently between w1 and w2. 93.5 s |
| 25 | Do the 9 rows repeat | inline script: 9 single-call requests, one `order=serial` request | 9 of 9 singly, 9 of 9 serially on w3 |
| 26 | What is the shape of the cluster | inline script, three requests (4,608, 19,008 and 3,581 calls) | Appendix C: only at exactly `p = 0.9`, only at `k = n - 1` cumulative, 92 of 512 values of `n` |
| 27 | Offline verification of the exhaustive batch | `batchprobe2 secheck se-digests.txt` with each backend | Hard x87 on AMD: 58 of 66 as they are, 66 of 66 with the 9 listed rows replaced. Software x87: 25 of 66 as they are, 31 of 66 with the 9 replaced |
| 28 | How many rows does the software x87 add | diff of the two backends' outputs | 57 of 4,294,290 rows in 35 chunks; none of them among the 9. Software x87: 83,100 rows per second on 8 threads |
| 29 | One chunk in wasm in a browser | `w/wasm/`: a wasm32 cdylib with raw exports and no imports (so no wasm-bindgen), `run_browser.py` serving a page to the Playwright browser binaries started headless | 65,536 uniform BINOM.DIST rows, release: Chromium 143 3.3 to 4.3 s, Firefox 157 3.3 to 4.3 s, node 3.5 to 5.2 s, bun 3.7 to 4.4 s; native software x87 2.0 s. Dev profile in Chromium: 10.6 to 16.8 s. Chunk 0 of the hand-run million gives Excel's digest in every engine; chunk 9 fails on row 600766 only and passes with that row replaced. wasm equals native software x87 wherever compared. This host has no chromedriver or geckodriver, so `wasm-bindgen-test-runner` cannot run here |
| 30 | The language as a reference model | `w/gen/`: `python3 check2.py`, `full_check.py`, `golden.py`, `verify_golden.py` | Section 3.5. 26 batches, 28,273,821 rows expanded in about four minutes on four processes; 15 refusal cases in the original check2.py; every count of this plan comes out |
| 31 | BINOM.INV cost ramp over `n` | `python3 ramp.py BINOM.INV` (64 calls a step, `n = 2^6, 2^8, ... 2^30`, 8 values of `p` by 8 of `alpha`, one request at a time, stop rule on predicted time) | Baseline for 64 calls at `n = 8`: 0.21 to 0.29 s. Every step 0.20 to 0.37 s; no growth; 0 discrepancies in 832 calls; no deadline event |
| 32 | BINOM.INV and CRITBINOM at large `n`, more calls | inline script: 256, 1,024 and 4,096 calls, `n` log-uniform in [2^12, 2^31), `p` and `alpha` uniform | 4,096 calls in 0.66 s and 0.68 s; 0 discrepancies in 10,752 calls. The stop rule ended the ramp before 16,384 calls (predicted 3 s). Our engine: 4,060 calls per second on one thread at small and at large `n` |
| 33 | Do the digests repeat across hosts, hours and workers | inline script: the hand-run million again, one chunk in flight; two chunks of `small-exhaustive` with `order=serial` | 16 of 16 digests equal to round 1's, asked about two hours later from another client host (44 s). Chunks 0 and 45 on w3 with multithreaded calculation off: equal (7.1 and 7.4 s a chunk, 9,000 calls per second) |
| 34 | Do the manifest definitions survive the five attacks | inline script over the two backends' outputs for `small-exhaustive`, Excel's digests of runs 1 and 2 and the smoke run (chunks 0 and 33 alone) | Section 5.6: listed row and new difference in one chunk (35 unexplained chunks, 57 rows located without Excel, then 66 of 66 for both backends); planted difference located; forged listed value refused; chunks asked alone equal the full run; two runs' chunk lines byte-identical; extending `n` keeps 65 of 66 argument digests |
| 35 | What identifies an Excel | the environment entries of the service hello | 24 environment ids, 4 file versions (20527.20150, 20527.20196, 20625.20108, 20625.20142). The ids differ in add-in lists, calculation threads and separators; the fields of the Excel key of section 5.1 give 4 keys |
| 36 | Detection power: the builds | `build_old.sh <revs>`: `git archive <rev> Cargo.toml Cargo.lock crates/calc-value crates/calc-catalogue crates/calc-func`, one probe source, one target folder, builds named by the tree hash of the three crates | 23 distinct engines for 12 fixes and their parents (two pairs share a tree), 47 to 91 s each with 4 jobs; no source change needed back to 2026-11-26 |
| 37 | Detection power: the diffs | `python3 gen/expand.py rows` (14 row files, 20.6 million rows, 130 s on four processes); `python3 detect.py <fix> ...` (both engines over every row file, 8 threads) | Section 9.4. About 90 s a fix. The engine before dc-ztvv.26.129 was stopped by the 40 s watch on 138 BINOM.INV invocations |
| 38 | Detection power: Excel's verdict | `python3 detect_ask.py` (one request per batch, at most 200 differing invocations) | Section 9.4: 3,341 invocations asked in 27 requests |
| 39 | A preview of the pilot | `preview.sh`: each expanded batch live at `7c50f128a`, one batch at a time, four chunk requests in flight | Section 9.5: 16,336,806 invocations in 13 runs beside BINOM.DIST's `small-exhaustive`, 775 discrepancy rows. BINOM.INV's `small-exhaustive`: 3,164,832 invocations in 40.5 s, 0 discrepancies; our engine 367,000 per second on 8 threads at `n` up to 32 |
| 40 | The round-2 generators, live | `preview2.sh` | 4,583,938 invocations in 10 runs, 41 discrepancies: 24 NEGBINOM.DIST masses at `p = 0.000222` and 17 NEGBINOM.DIST rows near the mode at large counts |
| 41 | A third run, and a restart | `python3 se_run.py se3 ...`, 41 minutes after the first | 66 of 66 digests equal. The worker's batch counter (`++Batches` in `Program.cs`) was 1,687 for w1 twenty minutes earlier and 557 to 678 in this run: its Excel had been replaced. `broker.py` does that after 5,000,000 calls, 10,000 batches or four hours, so this round's own volume caused it; nobody restarted a worker by hand |
| 42 | Do the legacy names answer as the newer ones | `python3 se_run.py legacy-binomdist ...` and `legacy-critbinom ...` with the newer names' digest tags | BINOMDIST: 66 of 66 digests equal to BINOM.DIST's, the same 9 discrepancies. CRITBINOM: 49 of 49 equal to BINOM.INV's, 0 discrepancies. 83 s and 62 s |
| 43 | Can a boundary batch see the inverse side of dc-j9k.76 | inline script: 1,000,000 forward cumulative rows on the complement midpoints (`n` 1..2,000, `k` 0..8) through both engines; `alpha` = the fixed engine's answer and its two neighbours; BINOM.INV through both engines and Excel | 134 forward rows differ; 134 of the 402 boundary invocations differ, Excel equals the engine after the fix on 134 of 134. Control from 20,000 random forward rows: 1 of 53,355 differs (a gain); 0 discrepancies against the fixed engine in 53,757 live calls |

## 11. Rollout and acceptance

The epic covers millions of invocations per function and the path from discovery through confirmation, a fix and a sibling replay. Milestones below use historical numbers as reproducible baselines and name their host and external dependencies. Capture never overlaps another batch. No independent power command, trace-marker rollout or worker-side generator is planned.

**GB.W · Establish the Windows reference and locale evidence.** Windows Ryzen. Replay the fsf2 bundle offline at 7c50f128a. Compare 16 chunks / 1,000,000 calls and 66 chunks / 4,294,290 calls with the Linux EPYC (16/16 and 58/66 before substitution, 66/66 after nine). Run the same frozen trig and linked libm cases on both hosts, naming instructions/functions, input bits, runtime and every difference. Record the domain on which equivalence was demonstrated. Windows Touchstone step: extend OwnedExcel.cs with user_culture and documented Application.International settings, retain full-key observations, test two locale/separator configurations. Admit text/date only after this evidence.

**GB.1 · Expand portable, indexed generator batches.** Linux native and wasm (headless browser binaries or JS wasm runner), no Excel. Expand all 39 reviewed batches with every declared call template; compare every length, canonical identity, vector, first-chunk and whole-batch input hash against the corrected reference. Reproduce 4,294,290 BINOM.DIST arguments and 1,486,448 small-p inputs. Compare indexing to nested loops across the ten full_check batches, pass all refusal cases and 32 counter outputs, measure at least 500,000 rows/s single-thread on small-exhaustive. Expose u64 len/at and fuzz batch expand with streaming 128-bit distinct checks per call.

**GB.2 · Find changed invocations on one host.** After GB.1. Linux, no Excel. Port lossless typed tokens and the direct witness invocation path, run watched batch eval and same-host batch diff. Prove token equality against typed::compare and preserve every transport-only error and engine fault. Detect 116 BINOM.DIST small-p-decimal changes across db99120f6 and zero small-exhaustive changes, and 1,815/2,107/915 across ea5d387d9 on dyadic-p/small-p-decimal/p-edges with the historical input set. Locate 57 software/hardware differences beyond the nine shared rows on EPYC. Compare 1 vs 8 threads and dev vs perf, target 100,000 BINOM.DIST evaluations/s/thread.

**GB.3a · Capture and resume checked Excel chunks.** After GB.2. One scheduled capture runner, Touchstone bulk. Extend touchstone-client for order, request_id and worker b. Implement batch run, full Excel key and SHA-256 digests, atomic resume, storage verification and batch diff --ask. Capture 4,294,290 BINOM.DIST calls, 66 complete chunks including 64 #NUM! values. Interrupt after at least 20 chunks and resume to byte-identical completed chunks. Detect a changed key or partial chunk, store zero matching readings. Compare the 116 historical diff rows to Excel within the seconds budget. Capture logs outside main git.

**GB.3b · Confirm individual differences on serial Excel.** After GB.3a. Same runner and Excel at bulk priority. Audit two chunk ranges in serial slices of at most 4,096 and 32 singles. Recover all nine historical small-exhaustive differences singly and serially at the same Excel key, report each confirmation or flake. Prove stale listed offsets disappear after an argument edit, conflicting values and forged substitutions fail, and scratch findings cannot enter bank or tracker. Normalize by scoped identities.

**GB.4-amd · Locate and classify EPYC and software-x87 differences.** After GB.3b. AMD Linux, offline locate then Touchstone bulk for individual confirmations via the runner. Verify 66/66 small-exhaustive chunks with nine substitutions at 7c50f128a. Locate the additional 57 software rows in 35 unexplained chunks against substituted verifying answers. Re-ask before banking, separate arithmetic/flush from transcendentals and leave unexplained causes open before filing on dc-d24r4. Run a timed wasm sample in Chromium and Firefox including one known disagreement. Serve manifests over HTTP, size sub-chunks to 60 s per browser.

**GB.4-intel · Measure Intel differences on the same host.** After GB.3b. Intel Linux. Judge HEAD against its parent with same-host batch diff. Replay all 1,000,000 historical rows and locate 12 differing hard-x87 rows at the historical build. Verify the 66 small-exhaustive chunks, report distinct differences or unresolved chunks. Only the scheduled runner asks Excel for missing evidence. Leave reference counts to AMD/Windows and vendor policy to the CPU study.

**GB.4-win · Publish Ryzen/UCRT reference counts.** After GB.W, GB.3b. Windows on Excel's Ryzen. Verify both historical batches offline (1,000,000 and 4,294,290 calls), name all 82 chunk outcomes and compare the observed before/after substitution counts to GB.W and the EPYC results. Record both class keys and investigate disagreement. Run offline outside Excel capture hours at low priority.

**GB.5 · Bank and explore two confirmed pilot clusters.** After GB.3b, GB.4-amd, GB.4-win. Touchstone bulk, reference classification from GB.W/4. Confirm, bank and file at least two pilot clusters through the witness harvest and sweep dedupe paths. Include the nine historical BINOM.DIST rows and a second cluster. Map the p=0.9 edge across 512 trial counts and eight neighbouring probabilities (92 historical differences at the centre); reproduce on a live diamond recipe. Quote counts located, re-asked, banked and still open.

**GB.7 · Exercise the seven binomial functions and their siblings.** After GB.4-intel, GB.5. Excel bulk plus AMD/Windows verification. Run all seven named functions over millions of invocations each, totalling at least the 25.2 million preview calls in budgeted visits. Track all seven historical clusters A–G with singly/serially confirmed witnesses, bank all seven and close at least one against its live diamond recipe with gains/losses. Apply a lesson outside discrete_dist.rs and confirm at least one defect there. Use original preview input bits when testing an old discovery. Give class-specific counts and account explicitly for already fixed cases.

**GB.8 · Show verified coverage on Function Bank and status.** After GB.7. Linux, no Excel. Publish distinct invocations, discrepancies and open clusters for all seven pilot functions from batch-status.tsv with claim, Excel key, class, source revision, sample scope and stale state. Reconcile both views to the same counts; preserve the two existing corpus and bank denominators. Document what a lane measures and quotes at close.

**GB.10 · Repeat five lessons and schedule affordable audits.** After GB.7. Touchstone bulk, Linux and Windows keepers. Run five measured lessons on every applicable sibling; report functions, invocations, discovered/confirmed/banked rows per lesson. Demonstrate one nightly offline replay on each keeper and one budget-capped 0.5% live audit with actual counts and Excel seconds. Only the scheduled capture runner publishes chunk lines.

**GB.11 · Extend coverage to thirty functions and measure discoveries.** After GB.8, GB.10. Touchstone bulk. Cover the next 30 eligible functions in catalogue priority order; report distinct invocations and real diamonds discovered, re-asked and banked for each family including zero. Record a prospective detection-power measure and unresolved clusters per function; preserve protected Active rows, exactness dwell and periodic full bank. Track the 17 high-usage functions awaiting language extensions in section 12.

## 12. Next language extensions and limits

Seventeen of the top twenty functions by usage × complexity need more than scalar Value2 batches for their important uses. The language-extension queue below orders those functions by usage score. [Catalogue scores](../fuzz/order.tsv)

| Function | Usage score | Next batch capability |
|---|---:|---|
| SUM | 12.9488 | Typed ranges and arrays containing mixed cell kinds. |
| INDEX | 11.5188 | Shaped arrays and references, with the selected cell or reference recorded. |
| VLOOKUP | 11.2044 | Shaped lookup tables, search values, match modes and selected columns. |
| AVERAGE | 10.8141 | Range cells and literal arguments with their distinct coercions. |
| MATCH | 10.4936 | Lookup vectors, duplicates, missing keys and match modes. |
| MAX | 10.3786 | Mixed ranges and literal arguments at maximum-value boundaries. |
| MIN | 10.3771 | Mixed ranges and literal arguments at minimum-value boundaries. |
| AND | 10.2616 | Logical ranges with blank, text and error cells, plus literal arguments. |
| OFFSET | 9.7850 | Base references, offsets, window dimensions and reference identity. |
| SUMIF | 9.6777 | Criteria with paired, shaped criteria and sum ranges. |
| TEXT | 9.4679 | Format codes and locale-sensitive output under the recorded Excel key. |
| COUNTIF | 9.4265 | Criteria, wildcard text and typed ranges. |
| SUBTOTAL | 9.2216 | Referenced regions with recorded hidden and filtered row state. |
| VALUE | 8.6967 | Locale-sensitive numeric and date text, including effective separators. |
| CELL | 8.6637 | Reference position and the workbook or host facts requested by the information type. |
| DATEVALUE | 7.6749 | Locale date order and an explicit clock context for partial dates. |
| XIRR | 6.8906 | Paired dated cash-flow arrays and solver guesses near convergence boundaries. |

Add small array/range shapes and selected result cells using the existing transport, respecting its 1,000-row spill limit. Expose literal S/B and omitted arguments distinctly. Locale/date admission waits for GB.W. Keep subnormals and signed zero in protected sheet-case probes until in-formula argument forms land (dc-vs2xl.6). Track compound-formula, C API and VBA input construction under dc-rdyv3, including cases Value2 cannot write directly. Bound solver work by the measured ramp. A new language version needs exact typed inputs, reproducible index addressing and input vectors on native and wasm before any wider claim.

## Appendix A. Recipes for four unlike families

These are written to test the language, not to be run as they stand.

```
batch round/decimal-halves
  claim  sampled: decimal-typed x ending in 5 one place past num_digits, 0..15 digits, with 2 ulps either side
  call   ROUND(x, d)
  call   ROUNDUP(x, d)
  call   ROUNDDOWN(x, d)
  d    = ints 0..15
  m    = randint 1..999999
  x0   = (m * 10 + 5) / pow10(d + 1)
  x    = around x0 -2..2
  space  sample 2000000 of (d, m, x) seed 1

batch edate/all-serials
  claim  exhaustive: every serial 1..73050 (1900 to 2099), months -24..24
  call   EDATE(s, m)
  call   EOMONTH(s, m)
  s    = ints 1..73050
  m    = ints -24..24
  space  s * m

batch pmt/typed-loans
  claim  exhaustive: rate 0.0025..0.2500 step 0.0025 as typed, also divided by 12; nper 1..480; pv 1000 and 250000; both types
  call   PMT(r, n, pv, 0, t)
  r0   = dec 0.0025..0.2500 step 0.0025
  r    = distinct(r0, r0 / 12)
  n    = ints 1..480
  pv   = list 1000 250000
  t    = list 0 1
  space  r0 * r * n * pv * t

batch text/number-formats
  claim  exhaustive: 6 format strings, 3-decimal values -2..2 and powers of ten 10^-12..10^12 times 1, 2.5, 9.995
  call   TEXT(v, f)
  f    = list "0" "0.00" "#,##0" "0.0E+00" "0%" "# ?/?"
  v    = cat(dec -2.000..2.000 step 0.001, pow10 -12..12 x 1 2.5 9.995)
  space  f * v
```

What this exercise showed: derived values need `pow10`, unary minus and `distinct`; two axes
sometimes have to be joined under one name (`cat`); text arguments travel as cell text; a function
with a solver (RATE, IRR) needs nothing new in the language, only bounded arguments and the cost
probe.

Round 2's reference model parses all four as printed and found that two of them repeat
invocations: the PMT recipe has 384,000 rows and 372,480 distinct invocations (a typed rate
divided by 12 equals another typed rate), and the TEXT recipe 24,456 rows and 24,420 distinct
(the decimal grid and the powers of ten overlap). They stay as printed, because the golden
vectors of milestone 1 are made from them. Report both counts for each exhaustive recipe.

## Appendix B. The 13 rows of the hand-run batch

BINOM.DIST arguments as binary64 bits (`number_s`, `trials`, `probability_s`, `cumulative` as 0 or
1), Excel 16.0.20625.20142 on Ryzen 7 4800H, each repeated singly and in serial order. Differences
are our answer minus Excel's in ulps, with hard x87 on Intel Haswell and with the software x87 at
master `27a49f1e0` (round 1), and with hard x87 on AMD EPYC at `7c50f128a` (round 2; the binomial
kernels are the same at both commits, and the software x87 gave the same six differences on both
hosts). **With hard x87 on AMD every one of the 13 rows equals Excel.** The class column is
corrected accordingly. The rows are also in `~/codex-runs/fsf1/w/m10-diamonds.json`, and all million
rows of the hand-run batch are kept as `rows-m5.bin` beside it (they came from a Python generator,
so no recipe re-creates them).

| Index | Arguments | Excel | Hard, Intel | Software | Hard, AMD | Class |
|---:|---|---|---:|---:|---:|---|
| 285426 | `408b400000000000 4095d00000000000 3fee236427e3c783 0000000000000000` | `07c9f3dca477c31d` | -830 | -830 | 0 | Intel hard x87 and software x87 |
| 444930 | `4041800000000000 405bc00000000000 3fe63fcf31197a38 0000000000000000` | `3ca741db72a902d8` | -47 | -47 | 0 | Intel hard x87 and software x87 |
| 766896 | `408f380000000000 40a4800000000000 3fda98cad7af9d66 0000000000000000` | `3ef6577030a77e88` | +1 | +1 | 0 | Intel hard x87 and software x87 |
| 849817 | `4032000000000000 404d000000000000 3fe13635167fdc42 3ff0000000000000` | `3f398ef560f5f390` | +5 | +5 | 0 | Intel hard x87 and software x87 |
| 943256 | `404e000000000000 4090840000000000 3fe287b5399215de 0000000000000000` | `03b348d527965c5b` | +617 | +617 | 0 | Intel hard x87 and software x87 |
| 166060 | `40a1fc0000000000 40a8a40000000000 3fe2b7bdd14392f3 0000000000000000` | `329c25055cc8d38c` | -451 | 0 | 0 | Intel hard x87 only |
| 254890 | `4095c00000000000 409de80000000000 3fe2926e1bf6981e 0000000000000000` | `378b606687686c58` | -219 | 0 | 0 | Intel hard x87 only |
| 735720 | `406f000000000000 4086c00000000000 3fe7749252ce6d3c 0000000000000000` | `29a242e418ab915d` | +293 | 0 | 0 | Intel hard x87 only |
| 808457 | `4044800000000000 4088700000000000 3fd9b928a8724cb4 3ff0000000000000` | `28798d896f3e7058` | +1 | 0 | 0 | Intel hard x87 only |
| 861408 | `4082b00000000000 408c880000000000 3fcea86b86cfda68 0000000000000000` | `1fd13869e7697cbf` | -552 | 0 | 0 | Intel hard x87 only |
| 914686 | `40a0280000000000 40a6d00000000000 3fd9b82131c572b4 0000000000000000` | `0d0bffdb27facbfb` | +1792 | 0 | 0 | Intel hard x87 only |
| 990815 | `40982c0000000000 4099bc0000000000 3fefc9154d33f861 3ff0000000000000` | `33959e4dd0273e42` | +346 | 0 | 0 | Intel hard x87 only |
| 600766 | `4077400000000000 40acf20000000000 3f9649c4e7ec5a40 0000000000000000` | `257e987126e76b31` | 0 | -979 | 0 | Software x87 only |

Owners after round 2: all 12 rows with an Intel difference belong to dc-ymjf.7 (the first rows to
ask an Intel Excel); the 6 rows with a software-x87 difference belong to dc-d24r4. Round 2 recorded the EPYC comparison on those beads. GB.W owns the reference result. They are not banked yet: a bank row is written against the committed kernel
through the witness path, in GB.5.

## Appendix C. The discrepancies of `binom.dist/small-exhaustive`

Round 2, Excel 16.0.20625.20142 on Ryzen 7 4800H (environment `00851215b6f4`, workers w1 and w2),
engine `7c50f128a`. Nothing is banked; the coordinator decides the owner. Index is the invocation's
position in the batch (`n` slowest, then `k`, then `p`, then `cum`).

**Observed on Linux EPYC, hard x87: 9 discrepancies in 4,294,290, one cluster.** Each was
repeated by Excel singly and in serial order on w3. The software x87 gives the same nine answers
as AMD hardware.

| Index | Invocation | Excel | Ours minus Excel, ulp |
|---:|---|---|---:|
| 17817 | `BINOM.DIST(2, 3, 0.9, TRUE)` | `3fd15810624dd2f0` | +1 |
| 39839 | `BINOM.DIST(4, 5, 0.9, TRUE)` | `3fda35696e58a32e` | +2 |
| 504303 | `BINOM.DIST(20, 21, 0.9, TRUE)` | `3fec7fa3bf83cd00` | +1 |
| 810609 | `BINOM.DIST(26, 27, 0.9, TRUE)` | `3fee23a329a9a150` | +1 |
| 1120919 | `BINOM.DIST(31, 32, 0.9, TRUE)` | `3feee6b66e5bda42` | +1 |
| 1639437 | `BINOM.DIST(38, 39, 0.9, TRUE)` | `3fef79760be226fe` | +1 |
| 2970767 | `BINOM.DIST(52, 53, 0.9, TRUE)` | `3fefe138c927b246` | +1 |
| 3661457 | `BINOM.DIST(58, 59, 0.9, TRUE)` | `3fefefa4a99a0062` | +1 |
| 4292087 | `BINOM.DIST(63, 64, 0.9, TRUE)` | `3feff6576b490a16` | -1 |

What the hand-made neighbourhood probe adds (section 10, row 26): with `k = n - 1`, cumulative,
`n` 1..512 and `p` from 4 doubles below 0.9 to 4 above, 92 of 4,608 invocations differ, all 92 at
exactly `p = 0x3feccccccccccccd`, by -1 (47 rows), +1 (44) or +2 (1) ulp; the first values of `n`
are 3, 5, 21, 27, 32, 39, 53, 59, 64, 69, 78, 81, 83, 87, 88. With `p = j/100` for j 1..99 and `n`
65..256, 55 of 19,008 differ, all at `p = 0.9`. At `p = 0.9` and `n` up to 512 there is no
difference at `k = n - 2`, at `k = n - 3`, in mass mode at `k = n - 1`, or at the mirrored
`k = 0, p = 0.1` in either mode (3,581 invocations). So the cluster is one argument value on one
edge of `k`, which is what an equality case looks like: Excel taking one arm at `p = 0.9` exactly
and we the other. That reading is a hypothesis for the fixing lane, not a finding. The preview
(appendix D) later met the same edge at other probabilities: two dyadic values above 0.9 and four
values just below 1. The diamond recipe is three lines (`p = list 0.9`, `n = ints 1..4096`, `k = n
- 1`, cumulative,
with `around 0.9 -4..4` as the control), and the lesson for the siblings is "probability exactly
at a typed threshold of a kernel branch (0.9, 0.5, 0.1), `k` on the edge that makes the tail a
single power".

**Software x87 (the browser's route): 57 further rows**, on which it differs from AMD hardware and
therefore from Excel (the chunks verify on AMD hardware). 39 are masses and 18 cumulative; 18 are
1 ulp, 7 are 2 to 4 ulp and 32 are 5 to 1,024 ulp; 17 of the 57 are at `p = 0.346`. The first is
`BINOM.DIST(1, 8, 0.156, FALSE)`: Excel and AMD hardware `3fd85dcd8dbfb1f0`, software x87
`3fd85dcd8dbfb1f1`. The 57 indexes are in `~/codex-runs/fsf2/w/se-soft-vs-hard-indexes.json`; the
recipe and an index re-create each row. GB.4-amd owns confirmation and the arithmetic/flush versus transcendental split before any filing on dc-d24r4.

## Appendix D. The discrepancies of the pilot preview

Round 2, Excel 16.0.20625.20142 on Ryzen 7 4800H, engine `7c50f128a` with hard x87 on AMD EPYC.
Every row is in `~/codex-runs/fsf2/w/disc-pv-<batch>.jsonl` with its index, argument bits, Excel's
answer and ours; the recipes are in `~/codex-runs/fsf2/w/gen/recipes/`. Nothing is banked and no
row was re-asked singly except the nine of appendix C; GB.3b re-asks and GB.5/GB.7 bank and file
them. The coordinator decides the owners. 825 rows in 25.2 million invocations fall into seven
clusters, four of them on one edge, the count one below the number of trials:

| Cluster | Where it was found | Rows | Shape |
|---|---|---:|---|
| A. The last cumulative step at `p = 0.9` exactly | BINOM.DIST `small-exhaustive` 9 and `p-edges` 10; BINOM.DIST.RANGE `small-exhaustive` 121 | 140 | `BINOM.DIST(n-1, n, 0.9, TRUE)` and `BINOM.DIST.RANGE(n, 0.9, s, n-1)`, 1 ulp (some 2). Appendix C has the neighbourhood. The sibling batch found the same cluster through the other function without being told |
| B. The last cumulative step with `p` just below 1 | BINOM.DIST `p-edges` 518 rows, which are 259 distinct invocations; `dyadic-p` 2 | 520 | `k = n - 1`, cumulative, +1 to +3 ulp, at four of the 128 probabilities within 64 doubles of 1 (`1 - p` equal to 2, 12, 40 and 56 units of 2^-53) and at nearly every `n` tried (71 of 72). The two `dyadic-p` rows are at `p` 0.93359375 and 0.9189453125 |
| C. BINOM.DIST masses at large `n` | `large-n-sampled` | 27 | Mass mode, `n` from 423,209 to 2.08 x 10^9 (19 of the 27 at or above 2^26), -1 or +1 ulp, one -2. 27 per million of that distribution |
| D. BINOM.DIST.RANGE far tail: Excel answers `#DIV/0!` | RANGE `sampled` | 78 | All 78 have `s2 = n - 1` (the batch holds 12,973 such rows). We answer a number, 19 times zero and up to 0.00077. An Excel oddity to match |
| E. BINOM.DIST.RANGE, other | RANGE `small-exhaustive` 17; `sampled` 2 | 19 | 17 rows with `s2 = n - 1` and `p` from 0.33 to 0.46, 1 ulp. One row `(103, 0.9973..., 67, 102)` at -1 ulp. One row where we answer a negative number: `BINOM.DIST.RANGE(396, 0x3fc467a38da6b62c, 391, 392)`, Excel `0161899fcf5c882d`, ours `804571d8a7cdcbc8` |
| F. NEGBINOM.DIST masses at `p = 0.000222` | `negbinom.dist/small-p-decimal`, the dc-j9k.76 lesson applied to the sibling | 24 | Mass mode, `s` 2..8, `f` 2..31, +4 to +65 ulp, all at the one probability in 488 where BINOM.DIST had its complement midpoint before dc-j9k.76. This is what the sibling would show if it still used the complement that fix replaced in BINOM.DIST; the cause is not established |
| G. NEGBINOM.DIST near the mode at large counts | `negbinom.dist/large-near-mode` | 17 | 15 masses and 2 cumulatives, `s` from 795 to 14.3 million, -3 to +2 ulp. 17 per million |

`p-edges` repeats invocations: its ulp walks around 1 - 2^-53 and around 1 overlap, and so do
those around 2^-52 and 2^-53, so its 972,918 rows are 865,654 distinct invocations. Both counts describe the exhaustive batch. The capture runner can reuse one returned value at all offsets with identical typed inputs.
