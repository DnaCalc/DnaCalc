# Smart-fuzzer plan: the generator batch level

Requested by the owner on 2026-12-05. Planning round 1 (lane fsf1, dna-koderbot, an Intel host,
2026-12-05) wrote the plan; round 2 (lane fsf2, dna-firehorse, an AMD host, 2026-12-06) prototyped
its riskiest parts and changed the plan where the prototypes disagreed with it. This is a plan for
review; no engine, fuzzer or Touchstone code was changed. Companion files outside the repository,
on dna-firehorse: the proposed bead tree (`~/codex-runs/fsf2/beads-proposed.md`), the round report
(`~/codex-runs/fsf2/report.md`), the steps for the Windows machine
(`~/codex-runs/fsf2/RUN-ON-WINDOWS.txt`) and the prototypes (`~/codex-runs/fsf2/w/`; round 1's
are in `~/codex-runs/fsf1/w/`). Section 10 lists every measurement with its command; round 2's
are rows 20 onward.

Coordinator decisions on round 1 (2026-12-06), which this text now assumes: digests fit the
storage rule (section 2.4); archive rows leave routine replay function by function once that
function's detection-power check passes (section 8.2); no position on the CPU question until the
data is in, reporting stays per platform class, and the reference is Excel's own CPU.

## 1. The decisions, in short

1. **Two levels, kept apart.** The steered fuzzer we have stays as the discovery level: it is
   adaptive, small, and finds regimes and frontiers. The new level is the **generator batch**: an
   open-loop, deterministic enumeration of millions of invocations of one function, where every
   invocation is a pure function of (recipe, index). The two levels feed each other and are never
   added together in a score.
2. **No new Excel route is needed to start.** Touchstone's bulk route already is a worksheet grid
   (one Value2 rectangle of arguments, one filled formula column, one calculation, one read-back).
   Measured from this Linux host: 1,000,000 BINOM.DIST calls in 13.3 s (75,000 calls per second),
   the same digests on three runs, and grid answers equal to single-call answers on every row
   tested. The 50 to 550 calls per second in the playbook were solver functions in small steered
   rounds, not the limit of Excel or Touchstone. Our own engine evaluates the same rows at 307,000 per second
   on one thread.
3. **A recipe language, `dnacalc-gen/1`.** A batch is a few lines of text: named axes (integer
   ranges, decimal-typed grids, dyadic grids, ulp walks, binades, counter-based random draws,
   derived variables), a space built from products, zips and samples, and a call template. Every
   node has a length and an `at(index)` function, so (recipe, index) reconstructs any invocation
   on any platform. Recipes are self-contained; hints and domain specs are used to draft them and
   are not read at run time.
4. **Chunk digests instead of readings.** A batch is cut into chunks of 65,536 invocations. For
   each chunk we keep a 128-bit digest of the arguments and a 128-bit digest of Excel's answers,
   under a key for the Excel build and CPU, and we keep Excel's answer for every row on which any
   of our platforms has differed. With
   those two things any platform (Linux, Windows, wasm in a browser, the soft-x87 build, later
   macOS) checks every invocation against Excel offline and gets an exact discrepancy count. Excel
   is asked again only for chunks that differ. No matching reading is stored: 15 million
   invocations are 231 chunks, a few KB. Section 2.1 shows this procedure working on real data.
5. **One honest unit: the invocation, with its shape and its platforms.** A batch line reads, for
   example, "BINOM.DIST: 15.1 million invocations in 7 generator batches, 5 discrepancies, Excel
   16.0.20625 on Ryzen 7 4800H; engine at `<commit>` with hard x87 on the same CPU". It is
   reported apart from the corpus headline and apart from the function bank. Every batch carries a
   one-line claim of what it enumerates (exhaustive over a named finite set, or sampled from a
   named distribution). No percentage of the input space is ever shown.
6. **Detection power is the measure of a generator set, not its size.** A function's batches are
   accepted when they rediscover that function's past defects: the engine from before each past
   fix is run offline over the batches and must differ from today's on rows where Excel agrees
   with today's. Measured in this round for the last binomial fix (dc-j9k.76), in detecting rows per
   million: a uniform sample 0, small probabilities sampled 10, a decimal grid of small
   probabilities 78, a batch constructed from the rule the fix teaches 39,614. Excel confirmed
   every detecting row it was asked (426 calls in all).
7. **Our CPU is part of the answer too, and only Excel's CPU vendor can judge the engine.** The
   million rows that gave 12 discrepancies with hard x87 on an Intel host give 0 with hard x87 on
   an AMD host: the same engine there reproduces all 16 of Excel's chunk digests as they are. The
   software x87 (the browser's route) differs from AMD hardware on 6 of those rows, and on 5 of the
   6 it gives the Intel answer. A batch result is therefore stated per platform class (x87 route
   and CPU vendor), the class with Excel's own CPU vendor is the reference, and a row is an engine
   defect only if it differs there. "Differs with both x87 backends" proves nothing (round 1
   assumed it did, and 5 rows were misfiled as engine defects).
8. **Diamonds have a fixed path.** Every discrepancy is re-asked singly, banked as a discrepancy
   row, clustered, explored by the existing patient-zero, boundary and fractal tools, and turned
   into a small **diamond recipe** that is the fix's closing test and stays as a standing batch.
   The rule a fix teaches is written once as a **lesson** (a recipe template keyed by argument
   kind and kernel helper) and instantiated for every sibling function.
9. **Process stays light.** Nothing is added per commit. A lane that changes a kernel runs
   `batch diff` and `batch verify` for that function offline before it closes its bead. Keepers
   verify all batches offline at night. Batches run live when a recipe is new or changed, when a
   chunk differs, and when the Excel build changes.

### Words used in this plan

| Word | Meaning |
|---|---|
| Invocation | One function call with fully given argument values, evaluated by Excel and by our engine and compared bit for bit |
| Recipe, batch | The text that enumerates a set of invocations; the set itself, run for one function |
| Chunk, digest | 65,536 consecutive invocations of a batch; a 128-bit hash of Excel's answers for them |
| Manifest | The committed record of one batch on one Excel environment: digests and listed rows |
| Listed row | An invocation on which any of our platforms has ever differed from Excel, with Excel's answer |
| Platform class | Our numeric route and CPU: hard x87 on AMD, hard x87 on Intel, software x87 |
| Diamond | A confirmed discrepancy; its diamond recipe is the small batch that covers its neighbourhood |
| Lesson | A recipe template written from the rule a fix taught, applied to sibling functions |

## 2. Why this shape

### 2.1 A batch run by hand in this round

To test the idea before planning around it, one batch was run by hand: 1,000,000 BINOM.DIST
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

Round 2 then ran the first recipe of section 3.1 end to end against Excel, twice
(`binom.dist/small-exhaustive` for BINOM.DIST, 4,294,290 invocations in 66 chunks; section 10,
rows 23 to 28):

| Finding | Numbers |
|---|---|
| The rate holds when the client host is free | 57.6 s for 4,294,290 calls (74,500 per second), four chunk requests in flight; round 1 measured 75,000 on the million. The second run took 93.5 s (45,900 per second) while this host was also compiling; which side was the slow one was not measured |
| The digests repeat | 66 of 66 chunk digests equal between the two runs, although 61 of the 66 chunks were split differently between workers w1 and w2 |
| An exhaustive batch over typed values finds what sampling cannot | 9 discrepancies with hard x87 on AMD, all of one shape: `BINOM.DIST(n-1, n, 0.9, TRUE)`, +1 or -1 ulp (one +2). Excel repeated all 9 singly and in serial order. A uniform `p` never equals the typed 0.9 |
| The neighbourhood is sharp | Asked of Excel around the 9 rows (27,197 calls): the difference exists only at exactly `p = 0x3feccccccccccccd` (none of the 8 neighbouring doubles), only at `k = n - 1` in cumulative mode (not at `n - 2`, `n - 3`, not in mass mode, not at the mirrored `k = 0, p = 0.1`), and at 92 of the 512 values of `n` in 1..512. No other two-decimal `p` shows it for `n` up to 256. This is what an equality case of a branch test looks like (appendix C) |
| Offline verification works on an exhaustive batch | Hard x87 on AMD reproduces 58 of 66 digests as they are and 66 of 66 with the 9 listed rows replaced by Excel's answers |
| The browser's route has its own rows | The software x87 differs from AMD hardware on 57 further rows of this batch, for example `BINOM.DIST(1, 8, 0.156, FALSE)` by 1 ulp; with the 9 listed rows replaced it reproduces 31 of 66 digests. Excel was not asked: the digests already say that Excel equals AMD hardware on those 57 rows |
| Excel's oddities are part of the digest | 64 of the invocations answer `#NUM!` in Excel and in our engine: `BINOM.DIST(0, n, 1, FALSE)` for `n` 1..64 |

### 2.2 The lopsided scope

The owner's example was a lane report of "BINOM.DIST 23,761/23,761, BINOMDIST 2,113/2,113,
BINOM.INV 382/382". Besides the result above, two facts show how little such a line says.

- The steered fuzzer's own BINOM.DIST cases are mostly outside the function's domain. A local dry
  run of 50,000 cases gave 35,074 `#NUM!` predictions and 14,202 numbers (28%). The generic
  regions sample signs, magnitudes and types, which is right for finding error-path differences
  and wrong for measuring the numeric kernel.
- The steered fuzzer itself, run live on BINOM.DIST in this round with 5,000 cases, reports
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

Section 2.1 is the argument. Volume from a plain distribution found 12 rows, which is worth
having. It was blind to a defect that lives where `1 - p` rounds twice, because a uniform `p` is
below 2^-12 once in 4,096 rows and only a small share of those sit on a midpoint. Even the
decimal grid met the midpoint at one probability in 488. Generators have to be aimed at where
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
| Re-check sampled last-bit mismatches on real Excel | Every discrepancy is re-asked singly and in serial order on the worker with multithreaded calculation off before it is banked (guide entry 39). Done for the 13 rows of section 2.1. |
| The CPU and Excel build are part of every answer | A manifest belongs to one Excel environment (file version, CPU, bitness, calculation settings). Every report line names it, and names our platform class. Section 2.1 shows why our side needs this as much as Excel's. |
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
(batch, function) pair is one run with its own count. A call must use every independent axis of
the space, directly or through a derived value; otherwise the recipe is refused, because the
unused axis would repeat invocations (NEGBINOMDIST, which has no mode argument, gets its own
batch). The first batch enumerates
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
| Joined axes | `cat(dec -2.000..2.000 step 0.001, pow10 -12..12 x 1 2.5 9.995)` | The values of the first axis followed by those of the second, under one name. |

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
invocation has the reference `gb:<batch id>:<function>:<index>`.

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
- **Value2-exact values only.** Excel's `Range.Value2` does not carry subnormals or -0. The
  generator refuses to emit one, with an error that names the index. These inputs stay with hand
  probes (open question 5).
- **Identity.** The batch id and the run id are the first 16 hex digits of SHA-256 over canonical
  recipe text, as section 3.5 defines them. They are names. What binds Excel's answers to a batch
  is the argument digest of each chunk (section 5.1), so a rewritten recipe that enumerates the
  same arguments keeps its digests. Any change to the meaning of the language is a new version.
- **Golden vectors.** A committed table of (recipe, index, argument bits) is tested natively and
  in the browsers. That one test shows the generator is the same on every platform.

### 3.5 What the reference model settled (round 2)

Round 2 wrote the whole language as a throwaway reference model (`~/codex-runs/fsf2/w/gen/gen2.py`,
570 lines of Python: a text parser, every axis kind, ragged products, zips, samples and
concatenation) and ran this plan's recipes through it. All seven recipes printed in sections 3.1
and appendix A parse as printed, and every count this plan quotes comes out. `at(i)` equals plain
nested loops on every index of ten batches (3.1 million rows) and on samples of the other
sixteen. `small-exhaustive` from the model equals the same recipe written by hand in Rust and in
numpy, byte for byte, on all 4,294,290 rows. The outputs are milestone 1's test data:
`golden.json` (26 batches: ids, canonical text, lengths, 275 argument vectors, a hash of chunk 0
and of every batch's arguments) and `golden-mix.json` (the counter generator alone).
`SPEC-NOTES.md` beside them lists 30 places where the text above was wrong, ambiguous or silent,
with the choice the model made. Milestone 1 implements the model's choices; these are the ones a
reader of sections 3.1 to 3.4 must know:

| Point | Rule now |
|---|---|
| Identity | Three hashes, not one. The **batch id** covers the `gen` line, the batch name, the axis lines and the space line. The **run id** covers that plus one call line and names one (batch, function) run. The claim line is in neither, so correcting a claim or adding a second `call` line does not orphan a manifest. Canonical form: a line's tokens joined by one blank, literals as spelled, LF line ends |
| Comments | A whole line whose first non-blank character is `#`. `#` inside a line starts an error literal |
| `ulps` and `around` | One kind. The centre is a literal, one axis name or a parenthesised expression; the bounds are signed integer literals (`around x0 -2..2` cannot then be read as a subtraction) |
| Functions | `clamp(x, lo, hi)` is added (section 3.1 used it). `min` and `max` are defined by comparison, not by the platform's library |
| Key bytes | UTF-8 of `dnacalc-gen/1`, LF, batch name, LF, axis name, LF, the seed in decimal; the first 8 digest bytes read big-endian |
| `loguniform`, `mantissa`, `uniform`, `randint` | One 64-bit word per (axis, index). `loguniform 2^A..2^B`: binade `A + mulhi(u, B - A)`, mantissa the low 52 bits. `mantissa`: `[1, 2)` from the top 52 bits. `uniform A..B`: `A + (B - A) * ((u >> 11) * 2^-53)` in that order with no fused multiply-add. `randint A..B`: `A + mulhi(u, B - A + 1)` |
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
by `at(i)` in Python; the Rust interpreter has to be faster only than Excel's route.

### 3.6 Relation to what exists

| Existing piece | What happens to it |
|---|---|
| Domain specs (`domain.rs`, `spec_gen.rs`) and hint files | Unchanged for the steered fuzzer. `cargo xtask fuzz batch draft --func F` writes a starter recipe from the merged spec and hints (integer ranges, specials, edges with ulp walks, relations as derived axes, error edges) and from the lessons that apply to the function's argument kinds. A lane edits and commits it. Recipes do not read hints at run time, so a hint edit never changes a committed batch. |
| `recipe.json` (`dnacalc-fuzz-recipe/1`) | Stays the run record of a steered sweep. A batch run writes a manifest (`dnacalc-batch-manifest/1`, section 5.1) that reuses its provenance fields. |
| `rng.rs` helpers (`f64_to_compact`, `step_ulps`, `is_value2_exact`, `pow2_f64`, `pow_u64`) | Shared with the generator, which lives in a portable crate so the browsers can run it. |
| Regions of the steered fuzzer | Unchanged in the first rollout. Later the generic regions can take their Round 0 cases from recipes; that is noted as a simplification, not planned work. |
| Round prediction files | A batch needs none. The prediction is a function of (commit, recipe), and the frozen prediction is the list of our chunk digests computed before Excel is asked. |

Code placement: the interpreter, digest and manifest types go in `tools/calc-verdict` (portable,
already used by calc-func's browser tests); the runner goes in `tools/xtask-harness/src/fuzz/batch.rs`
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

The runner sends one chunk per request as one group at `bulk` priority, four in flight, and
compares each answer with the engine's as it arrives. Nothing in Touchstone, the broker or the
workers changes. Bulk work is shared between clients by estimated Excel time and never takes the
last worker, so single questions from other lanes are still answered.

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
| Arguments are cells holding the exact doubles | A formula literal goes through Excel's decimal parser; a boolean or text literal can coerce differently from a cell | Numbers always travel through Value2 cells and are read back per row. A batch claims cell arguments. Literal forms (`S`, `B` tokens) are separate invocations in a recipe |
| The calculation thread does not matter | Excel's calculation threads could carry different floating-point control state | Measured: 0 of 20,000 BINOM.DIST rows and 0 of 2,000 rows for each of the other six family functions differ between the 4-thread workers and w3; in round 2 two whole chunks of `small-exhaustive` asked with `order=serial` on w3 gave the digests of the 4-thread run. Each batch re-asks a fixed sample of chunks with `order=serial` on w3 |
| Row position and neighbours do not matter | Formulas are relative; a shared sheet could leak state | Measured: reversed order and mixed-function requests give the same bits. Touchstone's own leakage check repeats one batch in a hundred reversed on another worker |
| Precision as displayed off, manual calculation, iteration off, General format | These change stored values or results | They are fields of the environment entry, which the manifest pins by `env_id` |
| A fresh session agrees with a long-running one | State inside one Excel process | Touchstone's daily repeat in a fresh Excel. Round 2: `small-exhaustive` run REPRO_RUNS gave equal digests on all 66 chunks; the hand-run million asked again about two hours after round 1, from another client host and with one chunk in flight instead of four, gave round 1's 16 digests. A client cannot see a worker restart directly; the worker's batch counter in each answer frame (`b`) drops when one happens, and the runner records it so that a repeat across a restart is recognised when it occurs (REPRO_RESTART) |

Each manifest records this audit (`serial_chunks`, `single_calls`, `differences`). A difference
is not averaged away: the function is marked unsafe for grid evaluation, its batch claims nothing,
and the finding gets a bead.

### 4.4 Routes considered and set aside for now

- **Arguments generated in-sheet** (`SEQUENCE`, `ROW()` arithmetic). Touchstone does not admit
  request formula text for function calls, by design. In-sheet generation removes request bytes
  only, while the answers still have to come back, and array-lifted evaluation would be a second
  thing to prove equal. Not needed at the measured rate.
- **The generator inside the worker, answers hashed there.** The request would shrink to a recipe
  and an index range and the reply to digests, with values returned only for chunks whose digest
  differs from ours. A trivial `MAX` over the same arguments takes as long as BINOM.DIST (3.5 s
  for 250,000 calls), so today's rate is set by transport and the worksheet round trip, not by
  the function. This is the fastest design, and the one to build if catalogue-wide runs
  prove too slow: 500 functions at 10 million invocations each is 5 x 10^9 calls, about 18 hours
  of bulk time at 75,000 per second. It needs the Rust generator callable from the C# worker so
  that there is still one generator. It is the last milestone, built only on measured need.
- **Running the runner on the Windows machine** against the broker's local endpoint. The service
  README records 200,000 to 270,000 calls per second locally for elementary functions. This is a
  configuration choice for the scheduled runs and needs no new code. It also puts the engine on
  Excel's own CPU, which section 5.3 needs.

## 5. Running batches on our side, on every platform

### 5.1 The manifest

Round 2 attacked the round-1 definitions (section 5.6) and changed them. A manifest is now a text
file of lines, one per (run id, Excel key), committed, a few KB:

```
manifest dnacalc-batch-manifest/1
run      d0cc96f902d2354a  binom.dist/small-exhaustive  BINOM.DIST  invocations 4294290  chunk 65536
excel    3f6c1a09d2e4  16.0.20625.20142  "AMD64 Family 23 Model 96 Stepping 1, AuthenticAMD"  64-bit  precision-as-displayed off  manual  iteration off  1900
chunk    0   <argument digest>  <answer digest>
...
chunk    65  <argument digest>  <answer digest>
listed   17817  n:3fd15810624dd2f0
...
listed   4292087  n:3feff6576b490a16
```

- **Value token.** One canonical text form per value: `n:<16 hex digits>`, `b:0` or `b:1`,
  `e:<Excel's error text>`, `t:<UTF-8 text with backslash and line feed escaped>`, `z` for blank.
  One function in `tools/calc-verdict` produces it, with a property test: two results have equal
  tokens exactly when the one verdict path judges them equal. Without that test the digest would
  be a second verdict path.
- **Argument digest of a chunk.** The first 128 bits of SHA-256 over `dnacalc-batch-args/1`, LF,
  the function name, LF, then one line per invocation: its argument tokens, each led by its
  Touchstone kind letter. It names what Excel was asked, independent of how the recipe is written.
- **Answer digest of a chunk.** The first 128 bits of SHA-256 over `dnacalc-batch-answers/1`, LF,
  the argument digest in hex, LF, then one line per invocation: Excel's answer token. A chunk line
  is written only when every invocation of the chunk was answered under one Excel key, with no
  unread and no crashed row.
- **Excel key.** Twelve hex digits of SHA-256 over the fields that can change an answer: file
  version, CPU id, bitness, precision as displayed, calculation mode, iteration and date system,
  and the separator settings for a batch whose calls take or return text. Touchstone's environment
  id is not the key: the service knows 24 ids for 4 file versions, and they differ by add-in
  lists, calculation threads and separators. The ids that answered a run are provenance.
- **Listed row.** The index and Excel's answer for an invocation on which one of our platform
  classes has differed. A row stays listed after its fix.
- **Nothing else.** Every line is a function of (recipe, function, Excel). There is no time,
  worker, host, engine commit or count in a manifest, so two honest writers produce the same
  bytes. The batch id and name in the `run` line are a pointer for readers; validity comes from
  the argument digests.

What varies goes to `runs.jsonl` beside the manifests, append-only, one line per live run or
re-ask: time, host, tool commit, run id, Excel key, Touchstone environment ids, workers with their
batch counters, the request id of every chunk, seconds, the cost ramp, the grid audit (serial
chunks, single calls, differences), which engine commit and platform class found each listed row,
and each re-ask of a listed row. Verification results per platform class go to
`batch-status.tsv` (section 6.2), which is derived and can be regenerated.

### 5.2 Offline verification

For each chunk of the recipe as it stands today, a platform does this:

0. It computes the argument digest. If the manifest has no chunk line with that digest at that
   position, the chunk is **not captured**: Excel has not answered these arguments. A batch line
   is shown only when every chunk is captured.
1. It computes its own answers and compares them with Excel's at each listed index. That gives
   this platform's discrepancies among the listed rows, exactly.
2. It replaces its answers at the listed indexes with Excel's and hashes. If the digest equals the
   manifest's, the chunk is **verified**: every other invocation equals Excel bit for bit, and the
   chunk's discrepancy count is the count from step 1.
3. If the digest differs, the chunk is **unexplained**: it holds a regression, or a row that
   differs on this platform class and is not listed yet. Its count is then not known and is
   reported as "unexplained", never as a number.
4. An unexplained chunk is located by one of two routes. With Excel in reach: ask the chunk again
   (about one second) and compare. Without Excel: diff this platform's answers against any build
   that verifies the chunk, for example another platform class at the same commit or this
   platform at the previous commit. For that build, Excel's answer at every unlisted row is its
   own answer, so each differing row gets Excel's answer without asking, is written as a listed
   line, and the chunk must then verify. The digest checks the derivation: a wrong value in a
   listed line makes step 2 fail. Rows listed this way are re-asked singly and in serial order
   the next time Excel is in reach, as the last-bit guide requires, and the re-ask is logged.

Three properties follow, each shown on real data in round 2 (section 10, row 34):

- **A manifest with one verifying build is the whole oracle.** Excel's answer for every
  invocation of a batch can be re-created without Excel from the digests, the listed rows and any
  build that verifies. `batch-status.tsv` keeps the last commit at which each class verified
  each run, so such a build can always be rebuilt from history.
- **A listed row cannot hide a new difference in its chunk, and cannot be forged.** The software
  x87 on `small-exhaustive` leaves 35 chunks unexplained, 2 of which also hold a listed row;
  diffing against the hard-x87 build locates 57 rows without Excel, and with them listed the
  software x87 verifies 66 of 66 chunks with 66 discrepancies and hard x87 still verifies 66 of 66
  with 9. A fabricated listed value fails the digest of its chunk. A difference planted in a
  chunk that holds a listed row is located at its index.
- **What verification does not see:** a listed row whose wrong answer changes to another wrong
  answer. The count and the digest are unchanged. `batch diff` shows it, and the status line
  therefore carries, per class, a hash of the class's answers at the listed rows.

A chunk in which a capture finds more than 64 differing rows is **dense**: its rows are not
listed, its count at capture goes to the run log and the cluster's bead, and it is reported as
unexplained until the cluster is fixed and the chunk is asked again.

### 5.3 Platform classes and drift

A platform class is the numeric route plus the CPU that matters to it:

| Class | Where | Role |
|---|---|---|
| Hard x87 on AMD Zen 2 | The Windows machine (the Ryzen that runs Excel) | **Reference.** Same instructions as Excel's. The headline count is this class's. Not yet run: the steps and a cross-built binary are in `~/codex-runs/fsf2/RUN-ON-WINDOWS.txt` |
| Hard x87 on other AMD | dna-firehorse (EPYC, Family 23 Model 1, Zen 1), measured in round 2 | Verify, and stand in for the reference until the Windows run: 0 discrepancies in the hand-run million, 9 in `small-exhaustive`. Equal digests to the Zen 2 are expected and will be checked, not assumed |
| Hard x87 on Intel | dna-koderbot (Haswell), measured in round 1 | Verify. Its extra rows (12 in the hand-run million) are listed and labelled as CPU differences; they are the candidate rows for the Intel Excel study (dc-ymjf.7) |
| Software x87 | Native with `--features soft-x87`; wasm32 in Chrome and Firefox; later ARM and macOS | Verify. Its extra rows (6 in the hand-run million, 57 in `small-exhaustive`) are findings for the software backend (dc-d24r4). It is deterministic across hosts: built on the AMD host it gave the six differences round 1 measured on Intel, and wasm in Chromium and Firefox gave the native software answers on every row compared (section 10, row 29) |
| Unoptimised and optimised builds | Any host | Must give identical digests; measured identical on 2,000,000 rows |
| A build with CPU features (FMA, `target-cpu`) or rewritten arithmetic | The perf experiments AGENTS.md describes | Must give identical digests before it lands |

The browser test embeds recipes and manifests (both small) and verifies a rotating sample of
chunks within a time budget; the full software-x87 run happens natively with the feature flag,
which is the cheap stand-in for wasm numerics. The verify result records `cpu_id`, so two hosts
are treated as one class only after their digests have been seen to agree.

Round 2 measured the browser (section 10, row 29). One chunk of 65,536 BINOM.DIST invocations
takes 3.3 to 4.3 s in headless Chromium 143 and 3.3 to 4.3 s in headless Firefox 157 with a
release wasm build, which is 0.5 to 0.6 of the native software-x87 speed (round 1 guessed a
third). With the dev profile that the sweep's browser tests use today it takes 10.6 to 16.8 s.
The wasm answers equal the native software-x87 answers wherever compared (62,500 uniform
rows one by one, and two other mixes of 65,536 rows by hash), and chunk 0 of the hand-run million gives Excel's digest in Chromium,
Firefox, node and bun. So the browser sample is sized as follows: the batch test builds
calc-func optimised (a profile override for that one test), verifies 8 chunks per browser in a
60-second budget, chosen by rotation from the chunks that the native software-x87 run has
verified, and always includes one chunk with a listed software-x87 row so that the test is seen
to fail where it should. With the dev profile the sample would be 2 or 3 chunks. Browser start-up
adds 2 to 10 s. The module is 3.9 MB (1.1 MB gzipped).

Each known source of drift has a pair of runs that isolates it: the C library (glibc against
ucrt) is Linux against Windows on the same CPU vendor; x87 against binary64 emulation is hard
against software on one host; contraction and vector code are the perf build against the
unoptimised one. Drift shows as a chunk that verifies on one class and not on another at the
same commit, and the locating step of section 5.2 needs no Excel. This is the first check that whole worksheet results
agree between the software and hardware x87 backends; today only operation-level tests compare
them (`excel_numeric/mod.rs`, `soft87.rs`), and `tests/f1_support/x87_cpu.rs` carries 15 inputs
known to differ between AMD and Intel.

AGENTS.md requires equal counts between debug and perf before a performance change lands. Equal
chunk digests on the batches is a stronger form of the same check and can replace the full-bank
count comparison once batches cover the affected kernels.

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

### 5.5 More than one Excel

A second Excel (a new build, or an Intel machine when one exists) has its own Excel key, runs the
same recipes and writes its own manifests. Two manifests of one run are compared chunk line by
chunk line. For a chunk whose answer digests differ, Excel's answers under the older key are
re-created from a build that verified that manifest plus its listed rows, and compared row by row
with the new answers, which the runner has in hand at that moment; each differing invocation
becomes a build-drift record with both answers. An Excel build that no longer exists therefore
stays comparable, as long as a commit that verified it can be rebuilt. This turns the build-drift
recheck (dc-ymjf.3) into a routine batch run, and section 5.6 says what a new file version costs.


### 5.6 The definitions under attack

Round 2 attacked the manifest and digest definitions of round 1 with the five cases the
coordinator named and with others met on the way, on the real data of `small-exhaustive`
(section 10, rows 34 and 35). The first three columns say what was wrong; the last is the rule
sections 5.1 and 5.2 now state.

| Attack | What round 1's text allowed | What the prototype showed | Rule now |
|---|---|---|---|
| A chunk with both a listed row and a new difference | Step 2 failed the chunk, which is right, but the chunk's count in the meantime was undefined and asking Excel was the only way to list a row | Software x87: 35 unexplained chunks, 2 of them holding a listed row; 57 rows located without Excel; afterwards 66 of 66 chunks verify for both backends, with 66 and 9 discrepancies. A planted difference beside a listed row is located at its index. A forged listed value fails the digest | "Unexplained" is a state, not a number. Rows are located against any verifying build, and the digest checks every listed value |
| A recipe edit that keeps the name | The batch id hashed the whole text, so a corrected claim or an added `call` line orphaned every digest; with the id check skipped, listed indexes would point at other invocations | Extending `n` from 0..64 to 0..65 keeps the arguments of 65 of the 66 chunks; halving the step of `p` keeps none | Chunks are bound to their arguments, not to recipe text. After an edit, a chunk whose argument digest is unchanged stays valid with its listed rows; the others are not captured and need Excel, and the batch line is withheld until they have it. A batch grows at the end of its slowest axis, or by a new batch. A sampling space cannot carry the word "exhaustive" in its claim (checked by the parser); the rest of a claim is reviewed like code. The random key holds the batch and axis names, so renaming either changes the rows, and the argument digests show it |
| An interrupted run | "Resumable" was not defined, and the manifest's single `captured` and `counts` blocks had no true value after a resume at another commit or another Excel build | Chunks 0 and 33 asked alone, earlier, have the digests they have in both full runs | A chunk line is complete or absent and independent of every other chunk. The runner rewrites the manifest by atomic rename after each chunk; a resume asks the chunks without a line. Partial answers stay in memory. A piece answered under another Excel key voids its chunk and stops the run, which restarts under the new key. A deadline kill, an Excel crash or an unread row stops the batch and names the invocation; none is retried automatically. A manifest with missing chunks may be committed and claims nothing |
| Two writers of one manifest | "Written by the one scheduled runner or by the lane that adds a recipe" was a hope. The JSON manifest held a time, a commit and counts, so two runs always conflicted, and a JSON array merges badly | The canonical chunk lines of two runs five minutes apart are byte-identical. The union of two writers' listed lines (9 and 60, 3 shared) is 66 lines with no index holding two values | Every manifest line is a function of (recipe, Excel): two writers agree byte for byte or disagree about a fact. A merge is the sorted union of lines (`batch manifest normalize`). Two digests for one chunk, or two values for one listed index, under one Excel key are refused; the tool asks Excel for that chunk three more times, and then either corrects the line with a log entry or marks the function unsafe for batches and files a bead. `batch run` never rewrites a complete manifest (`--again` only compares), and `batch eval` cannot write one |
| A listed row whose Excel answer changes with the build | A new environment got its own manifest, which is right. But the bank row and the pinned test kept the old answer, section 5.5 assumed today's engine re-creates old Excel, and every new revision number forced a full re-run before any line could be shown | Not observed in the round. The service's registry holds 4 file versions among 24 environment ids; the build was round 1's throughout | Each Excel key has its own manifest and its own listed rows; status shows the newest complete key and names it. A run under a new key that meets a chunk whose answer digest differs from the older key's has the new answers in hand, re-creates the old ones, and writes one build-drift record per differing invocation with both answers and both keys. Such an invocation is a discrepancy for one of the two Excels whatever our engine answers, so storing it keeps the storage rule. Bank rows are keyed by Excel build; a drift row supersedes and never edits. On a new file version the runner first asks a rotating 5% of every batch's chunks; if all equal the previous key's digests, lines read "16.0.x.A; 16.0.x.B sampled, N chunks equal" and the full run completes in the background. An old Excel stays re-creatable only through a commit that verified it, which is why the status file keeps that commit |
| A wrong arbiter | "Differs on both x87 backends" was read as an engine defect | 5 rows misfiled; hard x87 on AMD equals Excel on all of them | The class is read from the reference platform (section 7, step 2) |
| Generator drift read as an engine difference | Golden vectors test about a dozen indexes per batch; a generator fault elsewhere on one platform would look like wrong answers | Three implementations of one recipe (Python model, numpy, Rust) agree on 137 MB of arguments, which is the check an argument digest makes | The argument digest of every chunk is checked on every platform at every verification, before any answer is compared |
| Digest and verdict path disagree | "The verdict path's result string" was undefined for text, booleans and signed zero | Not prototyped | One value token function in `calc-verdict`, with the property test of section 5.1 |
| Digests made from our own answers | Nothing kept a tool or a lane from writing digests of our answers, which is a golden file regenerated to force green | Not prototyped | Only `batch run` writes chunk lines, and the run log holds each chunk's Touchstone request id, which the broker's log can confirm. The keepers' nightly run asks Excel again for a random 0.5% of all chunks and compares digests; that also finds an Excel that changed under an unchanged file version |
| A repeat answered from a cache | The broker answers a resent request id from a 15-minute cache without evaluating | Each run here used new request ids, and 61 of 66 chunks were divided differently between the workers in the second run | A repeat run uses new request ids and logs them |
| Touchstone's environment id as identity | The manifest pinned `env_id`, and the serial audit on w3 has another id by design | 24 ids for 4 file versions | The Excel key of section 5.1 |

Two limits remain and are stated rather than solved. A chunk is a fixed index range, so an edit
that inserts invocations early in a batch moves every later chunk and needs a full re-run; the
rule "grow at the end" avoids it. And a client cannot prove which Excel process answered: the
worker's batch counter shows a restart, nothing more, and the broker's log is the only other
witness.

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
BINOM.DIST   generator batches   Excel 16.0.20625.20142 on Ryzen 7 4800H   engine <commit>
  small-exhaustive   4,294,290   exhaustive: every n <= 64, every k <= n, every 3-decimal p, both modes     0 discrepancies
  small-p-decimal    1,486,448   exhaustive: p = j * 10^-6 for j 1..488, n 1..256, six k, both modes          0 discrepancies
  uniform-control    1,000,000   sampled: n uniform 1..3,999, k uniform 0..n, p uniform, both modes           5 discrepancies (dc-xxxx)
  ...
  total: 15.1 million invocations in 7 batches, 5 discrepancies in 2 open clusters; detects 4 of 4 past defects
  other classes at <commit>: hard x87 on Intel Haswell 12; software x87 6 (native, all chunks; Chrome and Firefox, 64 chunks)
```

Only the `uniform-control` line and the last line hold measured numbers (section 2.1); the 5 is
the count common to both backends here, since the reference class has not been run yet. The rest
are placeholders the pilot fills. The Function Bank gets one block per function with these lines,
and `/status` gets one metric: total invocations, total discrepancies, functions with at least
one batch. Discrepancies are always shown as a count beside the total, never folded into a rate
that rounds to 100%.

### 6.3 What a batch claims and what it does not

A batch claims: for each of these N invocations, which anyone can re-create from the recipe and
an index, our engine at the named commit on the named platform class returned exactly the bits
that Excel of the named build on the named CPU returned from cell arguments, except the D listed.

A batch does not claim: anything about inputs outside its axes; anything about another Excel
build or CPU; anything about literal, reference, array or text forms of the arguments unless the
recipe enumerates them; anything about the function inside a workbook (the corpus measures that);
or any share of the input space.

Four rules keep a large number from standing in for coverage:

1. The claim line travels with the count everywhere the count is shown.
2. A batch is labelled exhaustive (over a named finite set) or sampled (from a named
   distribution). For a sampled batch with no discrepancy the detail view may state the bound
   that follows, "miss rate under this distribution below 3/N at 95%", and nothing stronger.
3. The quality measure of a function's generator set is detection power (decision 6): how many of
   the function's past defects the batches rediscover. It is shown beside the totals.
4. Where kernels carry trace markers, the batch report lists invocations per route and names the
   routes no batch reached. That list, not a percentage, is the coverage statement. Its reader is
   the lane writing generators, and it decides where the next generator goes.

## 7. Diamonds

A discrepancy found by a batch follows one path. Steps 1 to 4 are automatic.

1. **Re-ask.** The runner asks the invocation again as a single call and in serial order on w3.
   Confirmed, it is a diamond. Not reproduced, it is an Excel flake, recorded for Touchstone's
   leakage list and counted apart. A batch with thousands of discrepancies re-asks a sample of
   each cluster, not every row.
2. **Classify by platform.** The class is read from the reference platform, never inferred from
   two backends agreeing with each other. A row that differs with hard x87 on an AMD CPU is an
   engine defect. A row that matches there and differs with hard x87 on Intel is a CPU difference
   and goes to the CPU study (dc-ymjf.7). A row that matches there and differs with the software
   x87 is a defect of that backend (dc-d24r4); it may be both. A runner on a host that is not
   AMD marks its discrepancies "unclassified" until a reference host has verified the chunk, and
   files no engine bead for them. Round 1 did not have this rule and misfiled 5 rows.
3. **Bank row and cluster.** The diamond is written as a discrepancy row in the existing
   `dnacalc-witness-set/1` form with the id `gb:<batch id>:<function>:<index>`, harvested by the
   existing path, and listed in the manifest. The existing cluster key (kind, severity bucket,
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
   invocations that covers the region and its edges.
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

## 8. Process structure

### 8.1 Who runs what, and when

| Event | Action | Excel needed |
|---|---|---|
| A recipe is added or changed | Run it live; commit recipe, manifest and status line | Yes |
| A lane changes a kernel or a shared numeric helper | `batch diff` against the previous build and `batch verify --touched`, offline, before closing the bead; quote the lines in the close note | Only the rows that changed, and chunks that differ |
| Every night (keepers, Linux and Windows) | Verify all batches offline; a new unexplained chunk is a keeper finding | Only for chunks that differ |
| Milestone sweep | Browser verification of a larger chunk sample | No |
| The Excel build changes (a new `file_version` in the environment entry) | Re-run all batches live; report chunks whose digests changed | Yes |
| A cluster is fixed | Run its diamond recipe live; run sibling lesson batches | Yes |

Nothing here runs per commit, and `cargo xtask check` is unchanged. A manifest's lines are a
function of the recipe and of Excel, so two writers agree byte for byte or disagree about a fact
that the tool then settles by asking Excel (section 5.6). A manifest write is committed and pushed
at once, as a tracker write is.

### 8.2 How it fits the existing machinery

- **Sweep scheduler (dna-firehorse).** It keeps running discovery sweeps. It gains a second job
  type, a batch job (a recipe and a chunk range), run at bulk priority between sweep passes and
  resumable per chunk. Frontiers and textures the sweep finds are promoted into recipes as
  explicit centres with ulp walks.
- **Cluster triage.** Unchanged in order and rules. Intake improves: a cluster from a batch
  arrives classified by platform, with its sensitivity report and diamond recipe.
- **Lanes.** A function lane's close note quotes batch lines with their claims. "Every row
  matches" is no longer a sentence a close note can end on.
- **Bank tiers (dc-jkf7s) and the storage policy (dc-ztvv.26.7).** Both open beads get a concrete
  answer. Pinned stays as it is. Active keeps rows that have a reason. The archive tier
  (3,275,354 matching rows in the sized proposal) is what recipes replace: once a function has
  batches whose detection power is shown, its archive rows leave routine replay. Nothing is
  deleted from the evidence repository. This is an owner decision (open question 2).
- **Function Bank and `/status`.** One new block and one new metric, from `batch-status.tsv`.

### 8.3 What this simplifies or retires

1. Ad hoc volume scripts in research folders ("20,000 random rows, 19,984 exact") become recipes:
   the same work, re-creatable and counted.
2. The unseen-seed holdout re-sweep at closure becomes a one-line `sample ... seed <new>` batch
   plus the diamond recipe.
3. Build-drift rechecks (dc-ymjf.3) and the Intel comparison (dc-ymjf.7) become batch runs
   compared by digest, with candidate rows supplied by the Intel class's listed rows.
4. The debug-against-perf count comparison can use batch digests once the affected kernels have
   batches.
5. Routine replay of the full bank (892 s in 8 shards, per `docs/design/witness-bank-tiers.md`)
   shrinks as archive rows are covered by batches.
6. The `--audit-bank` retention planner can mark a row "covered by batch X" instead of writing a
   re-creation command per row.
7. The stray scratch probe `crates/calc-func/tests/zz_scratch.rs` (not wired into the integration
   target) and per-lane probe programs are replaced by `cargo xtask fuzz batch show <reference>`
   and `batch eval`, which print arguments, our answer and, with `--ask`, Excel's.

Every artefact has a reader and a decision:

| Artefact | Reader | Decision it changes |
|---|---|---|
| Recipe | Lanes, reviewers | What is enumerated; reviewed like code |
| Manifest | The verify command, keepers | Which chunks to ask Excel again |
| `batch-status.tsv` | Owner, the public pages | How far to trust a function |
| `batch diff` output | The fixing lane, the reviewer | Whether a change lands, and which lost rows need owners |
| Diamond report and recipe | The fixing lane | Where the defect is, and when the bead may close |
| Lesson | The batch planner | Which siblings get which batches |
| Route list | The generator author | Where the next generator goes |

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
functions when lessons are instantiated (milestone 9); it is not in these totals.

Three of these functions have open work today (BINOM.DIST.RANGE tail rows under dc-7me49,
NEGBINOM.DIST under dc-j9k.821, BINOM.DIST masses under dc-ymjf.2.25), and the hand-run batch has
already found 5 engine rows. The pilot is expected to find more. That is the point of running it.

### 9.2 Time per run

| Side | Rate | Pilot total (52 million) | Basis |
|---|---|---|---|
| Excel through Touchstone, from Linux | BINOM.DIST 75,000 per second in 62,500-call chunks; 20,000-call requests: BINOMDIST 27,000, BINOM.DIST.RANGE 32,000, NEGBINOM.DIST 38,000, NEGBINOMDIST 40,000, CRITBINOM 17,000, BINOM.INV 13,000 | About half an hour | Measured, section 10 |
| Our engine, hard x87, release, 8 threads | 1,640,000 per second (307,000 on one thread) | Under a minute if the other functions cost what BINOM.DIST costs; BINOM.INV will cost more | Measured for BINOM.DIST on dna-koderbot at load above 20 |
| Our engine, software x87, release, 8 threads | 246,000 per second (39,000 on one thread) | About 4 minutes on the same assumption | Measured |
| Our engine, unoptimised, 8 threads | 141,000 per second (28,000 on one thread) | About 6 minutes on the same assumption | Measured |
| wasm in a browser, release build | 15,000 to 20,000 per second in Chromium and Firefox (3.3 to 4.3 s a chunk); 3,700 to 6,200 with the dev profile | 8 chunks per browser in 60 s | Measured in round 2 |
| Our engine on the AMD EPYC host (load 15 to 30) | BINOM.DIST: 123,000 to 144,000 per second on one thread, 445,000 to 732,000 on 8; software x87 83,000 on 8. BINOM.INV: 4,060 on one thread and 16,500 to 21,600 on 8, at small and at large `n` alike | BINOM.INV's 6.4 million take about 26 minutes on one thread, 5 to 7 on 8 | Measured in round 2. For BINOM.INV one engine thread is slower than Excel's route (about 9,000 to 12,700 per second) |

On eight threads the engine is about twenty times faster than the Excel route for BINOM.DIST
(six to ten times on the loaded AMD host), so offline verification and `batch diff` are cheap
enough to run whenever a kernel changes. The inverse functions are the exception: our BINOM.INV
is a bisection over the cumulative and costs about 0.25 ms a call, more than Excel's 0.1 ms.

### 9.3 Acceptance numbers

The pilot is accepted on properties of the machinery. The discrepancy count is a result to
report, whatever it is.

1. **Generator determinism.** Golden vectors pass natively on Linux and Windows and in Chrome and
   Firefox. Sequential expansion equals `at(i)` for every index of every pilot batch.
2. **Excel reproducibility.** Every pilot batch run twice gives identical digests for every
   chunk, with the second run after a worker restart.
3. **Grid audit.** For every (batch, function) run, at least 2 chunks re-asked serially on w3 and
   at least 32 single calls, with 0 differences.
4. **Verification on every platform class.** The reference class (Windows on the Ryzen), hard x87
   on AMD Linux, hard x87 on Intel Linux, software x87 natively and the browser sample each end
   with 0 unexplained chunks, and every row that differs on one class only is listed with its
   classification and a bead.
5. **Detection power.** For each binomial fix of the last weeks (dc-j9k.76 at `db99120f6`, and
   the cluster fixes dc-j9k.747 to .749, .763, .783, .765 to .767, .590, .591), `batch diff`
   between the engine at the fix's parent and at the fix shows differing rows in at least one
   batch, and Excel agrees with the fixed engine on them. A fix no batch detects gets a new
   generator, and the check is run again. dc-j9k.76 already passes with `small-p-decimal` (116 rows)
   and with the constructed lesson (39,614 rows).
6. **A planted difference is found.** One answer flipped by a test hook is reported at its exact
   index, and the chunk digest fails on every platform.
7. **Diamonds are handled.** Every discrepancy is re-asked, classified, banked and clustered;
   each cluster has a bead, a report and a diamond recipe.
8. **Storage.** Recipes, manifests and status for the family stay under 300 KB, and
   `--verify-storage` finds no matching reading.

## 10. Measurements

### 10.1 Round 1

All on 2026-12-05 and 2026-12-06 from dna-koderbot (Intel Haswell under KVM, 16 CPUs, load 20 to 32) through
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
| 30 | The language as a reference model | `w/gen/`: `python3 check2.py`, `full_check.py`, `golden.py`, `verify_golden.py` | Section 3.5. 26 batches, 28,273,821 rows expanded in about four minutes on four processes; 16 refusals fire; every count of this plan comes out |
| 31 | BINOM.INV cost ramp over `n` | `python3 ramp.py BINOM.INV` (64 calls a step, `n = 2^6, 2^8, ... 2^30`, 8 values of `p` by 8 of `alpha`, one request at a time, stop rule on predicted time) | Baseline for 64 calls at `n = 8`: 0.21 to 0.29 s. Every step 0.20 to 0.37 s; no growth; 0 discrepancies in 832 calls; no deadline event |
| 32 | BINOM.INV and CRITBINOM at large `n`, more calls | inline script: 256, 1,024 and 4,096 calls, `n` log-uniform in [2^12, 2^31), `p` and `alpha` uniform | 4,096 calls in 0.66 s and 0.68 s; 0 discrepancies in 10,752 calls. The stop rule ended the ramp before 16,384 calls (predicted 3 s). Our engine: 4,060 calls per second on one thread at small and at large `n` |
| 33 | Do the digests repeat across hosts, hours and workers | inline script: the hand-run million again, one chunk in flight; two chunks of `small-exhaustive` with `order=serial` | 16 of 16 digests equal to round 1's, asked about two hours later from another client host (44 s). Chunks 0 and 45 on w3 with multithreaded calculation off: equal (7.1 and 7.4 s a chunk, 9,000 calls per second) |
| 34 | Do the manifest definitions survive the five attacks | inline script over the two backends' outputs for `small-exhaustive`, Excel's digests of runs 1 and 2 and the smoke run (chunks 0 and 33 alone) | Section 5.6: listed row and new difference in one chunk (35 unexplained chunks, 57 rows located without Excel, then 66 of 66 for both backends); planted difference located; forged listed value refused; chunks asked alone equal the full run; two runs' chunk lines byte-identical; extending `n` keeps 65 of 66 argument digests |
| 35 | What identifies an Excel | the environment entries of the service hello | 24 environment ids, 4 file versions (20527.20150, 20527.20196, 20625.20108, 20625.20142). The ids differ in add-in lists, calculation threads and separators; the fields of the Excel key of section 5.1 give 4 keys |

## 11. Rollout

Each milestone is sized for one lane run and ends with something that can be shown working.

| # | Milestone | Output | How it is shown to work | Needs |
|---|---|---|---|---|
| 1 | Generator language | `dnacalc-gen/1` parser and interpreter in `tools/calc-verdict` (portable): axes, spaces, `len`, `at`, canonical text, batch id. `cargo xtask fuzz batch expand <recipe> --index a..b` | Golden vectors and the sequential-equals-indexed property test, native and in both browsers; the binomial recipes and the four recipes of appendix A load and report their counts | Linux; browsers for the wasm test |
| 2 | Offline evaluator and `batch diff` | `batch eval`: our engine over a recipe in chunks, in parallel, each chunk in a watched child process, through the witness call path; chunk digests; rate report. `batch diff` between two builds | Two runs give equal digests; dev, perf and soft-x87 digests compared and every difference listed; `batch diff` between `2859bb3f0` and master on `small-p-decimal` returns the 116 rows of section 2.1, or explains any change | Linux |
| 3 | Live runner and manifest | `batch run`: cost probe, chunk requests at bulk priority, comparison through `judge_pair`, grid audit, re-ask and platform classification of discrepancies, resumable manifest | The 13 rows of appendix B, written as a zip of four lists, are classified as in the appendix when run on dna-koderbot; `small-exhaustive` run twice with equal digests; the planted difference found at its index; `--verify-storage` passes | Touchstone (real Excel), from Linux |
| 4 | Verification on every platform class | `batch verify` (native, soft-x87) and the browser test over embedded recipes and manifests; `batch locate` for a differing chunk | The reference count from the Windows machine for the milestone 3 batches; 0 unexplained chunks on each class; the software-only row is located from chunk 9 without Excel | Windows machine; an AMD Linux host; browsers |
| 5 | Diamonds | Bank rows from manifests, cluster key with platform class, route and axis stratum, patient-zero hand-off, diamond report and diamond recipe, bead filing through the sweep's path | The engine rows of appendix B go from manifest to bead with report and recipe; a closing check runs a diamond recipe live | Touchstone |
| 6 | Trace markers for the family | `trace::hit` markers for the regimes of `discrete_dist.rs` and the arms of `bratio`; route counts in `batch eval` | Route table for each pilot batch; routes no batch reaches are listed | Linux |
| 7 | The binomial pilot | The family's recipes, live runs, manifests, the detection-power check against past fixes, a pilot report | Acceptance numbers of section 9.3, each from tool output | Touchstone; Windows machine for criterion 4 |
| 8 | Accounting | `batch-status.tsv`, the Function Bank block, the `/status` metric, the paragraphs for AGENTS.md and the playbook, and a "Generator batches" section in `docs/design/smart-fuzzer.md` that replaces this plan as the reference | The pages show the pilot's lines with claims and platform classes; the corpus and bank numbers are unchanged | Linux |
| 9 | Lessons and scheduling | Lesson files with origin beads, the planner that instantiates them for siblings, batch jobs in the sweep scheduler, the keepers' nightly verify | The small-probability lesson instantiated for every function with a probability argument in `discrete_dist.rs` and its sibling kernels, and run; one nightly verify on each keeper | Touchstone; both keepers |
| 10 | Catalogue expansion | `batch draft` from specs, hints and lessons; recipes for the scalar numeric families in `order.tsv` order; the bank-tier decision applied | Batch lines for the next 30 functions; archive rows of covered functions out of routine replay, with the list recorded | Touchstone |
| 11 | Worker-side generation (only if milestone 10 shows the need) | A Touchstone protocol extension: recipe and index range in, digests out, values only for differing chunks | Equal digests to the client-side route on the pilot; measured gain | Windows machine; a Touchstone change agreed with its owner |

Milestones 1 to 3 are a strict sequence. After 3, milestones 4, 5 and 6 can run in parallel
lanes; 7 needs 3 to 6; 8 and 9 follow 7; 10 follows 8 and 9.

## 12. Open questions and risks

1. **Do digests of matching answers fit the storage rule?** A digest cannot be turned back into
   a value, and 15 million invocations cost a few KB. *Recommendation:* yes; add one sentence to
   dc-ztvv.26.7 saying digests are provenance, not readings.
2. **May archive rows leave routine replay once batches cover a function?** *Recommendation:*
   yes, function by function, only after the detection-power check passes for that function, with
   the list of rows recorded and nothing deleted from the evidence repository. Owner decision.
3. **What should the engine answer on a CPU that is not Excel's?** With hard x87 on Intel the
   engine gave 7 answers in a million that differ from Excel on AMD. Excel itself may give those
   answers on Intel; nobody has measured it. *Recommendation:* the plan takes no position and
   reports per class. The 7 rows go to dc-ymjf.7 as the first rows to ask an Intel Excel. Until
   then, lanes on dna-koderbot should know that their hard-x87 counts include CPU differences.
4. **Is Excel reproducible at this scale across sessions and days?** Three runs of a million
   agreed within one hour. A worker restart, a day's gap and a different worker mix are untested.
   *Recommendation:* round 2 runs one pilot batch three times across a restart. If a chunk ever
   differs between runs, that is a finding about Excel to investigate before any batch count is
   published.
5. **Subnormals and -0 cannot be sent through Value2.** They are outside every batch.
   *Recommendation:* say so in each claim where it matters, and keep these inputs with sheet-case
   probes that scale a cell in-sheet (guide entry 51 uses the function's own free arguments).
6. **Reference, array and text-heavy functions.** The first version covers scalar arguments
   (numbers, booleans, text and blanks through cells). *Recommendation:* add small arrays through
   the existing `aRxC` token when a family needs them; leave reference-reading functions to the
   steered fuzzer and the corpus until Touchstone evaluates ranges in bulk (dc-ztvv.26.11).
7. **Load on Touchstone.** The pilot is about half an hour of bulk time, and bulk is shared fairly
   and never takes the last worker. A catalogue run is many hours. *Recommendation:* batch jobs
   run from one place (the sweep host or the Windows machine) between sweep passes, never from
   several lanes at once, with the cost probe and a per-recipe time budget. Lanes use `batch diff`,
   which asks Excel a few hundred rows.
8. **Slow or endless calls.** A kernel loop on our side or a search in Excel can stall a chunk.
   *Recommendation:* evaluate chunks in a watched child process as the sweep worker does; bound the
   arguments of search-type functions until a cost ramp is measured; treat a deadline as a typed
   answer and stop the batch.
9. **Chunk size.** The 12 discrepancies of the hand-run batch sat in 8 of 16 chunks of 62,500 and
   in 12 of 245 chunks of 4,096. Listed rows cost nothing at verification, so density matters only
   when rows are first located. *Recommendation:* 65,536 by default, 4,096 for functions slower
   than 5,000 calls per second, decided again after the pilot.
10. **Detection power needs old engines.** Exporting `crates/` at an old commit and building a
    probe against it worked here for a commit one day old. Older commits may not fit today's
    runner. *Recommendation:* limit the check to fixes whose parent still builds under the runner,
    and for older fixes use their banked discrepancy rows as the test that a batch contains the
    regime.
11. **The language could grow without end.** *Recommendation:* keep the algebra closed. A set
    that the language cannot express is written as an explicit list by a script kept in the
    research folder. A new axis kind needs two recipes that want it.
12. **Sampling repeats.** A sampled batch can repeat an invocation. *Recommendation:* report
    distinct invocations beside the total and use the distinct count in the status line.
13. **A count can go stale.** A status line is true for one engine commit. *Recommendation:* the
    line shows the commit it was verified at; the lane that changes a kernel refreshes it; the
    keeper reports when the committed line no longer matches what it computes.
14. **The probe is not the application's route.** This round called `calc_func::invoke`
    directly; it agreed with the witness call path on 27,655 dry-run cases. *Recommendation:* the
    runner uses the witness call path with the Touchstone bulk context, and milestone 3 reproduces
    the 13 rows of appendix B as its first check.

## 13. What round 2 should do

1. Run the hand-run batch with hard x87 on the Windows Ryzen and on an AMD Linux host, to get the
   reference count and to confirm that the 7 Intel-only rows are CPU differences.
2. Run `small-exhaustive` for BINOM.DIST (4,294,290 invocations) end to end with a throwaway
   implementation of the recipe, for the first exhaustive batch line and a second measure of
   Excel's rate.
3. Measure Excel reproducibility across a worker restart and on w3 for one batch (open
   question 4).
4. Extend the detection-power check to the other past binomial fixes with `batch diff` between
   exported commits, and write the generator each undetected fix needs.
5. Time one chunk in wasm with the software x87 in a headless browser, to size the browser sample.
6. Extend the throwaway model (`gen1.py`) with a parser and the remaining axis kinds, run
   appendix A's recipes through it, and keep its outputs as the first golden vectors for
   milestone 1.
7. Run the BINOM.INV cost ramp with care (64 calls per step, watching the deadline budget).
8. Read the broker's batch log on Windows for the stage times behind the 13 seconds per million.
   A trivial function takes as long as BINOM.DIST (row 19), so most of it is transport and the
   worksheet round trip, which is what milestone 11 would remove.
9. Review the manifest and digest definitions against a reviewer's attack: a chunk with both a
   listed row and a new difference, a recipe edit that keeps the name, an interrupted run, two
   lanes writing manifests for one batch, a listed row whose Excel answer changes with the build.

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
ask an Intel Excel); the 6 rows with a software-x87 difference belong to dc-d24r4. None is an
engine defect on the reference class, so none belongs to dc-ymjf.2.25; round 2 said so in comments
on the three beads. They are not banked yet: a bank row is written against the committed kernel
through the witness path, which milestone 3 does.

## Appendix C. The discrepancies of `binom.dist/small-exhaustive`

Round 2, Excel 16.0.20625.20142 on Ryzen 7 4800H (environment `00851215b6f4`, workers w1 and w2),
engine `7c50f128a`. Nothing is banked; the coordinator decides the owner. Index is the invocation's
position in the batch (`n` slowest, then `k`, then `p`, then `cum`).

**Reference class (hard x87 on AMD EPYC): 9 discrepancies in 4,294,290, one cluster.** Each was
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
edge of `k`: an equality case, where Excel takes one arm at `p = 0.9` exactly and we take the
other. The diamond recipe is three lines (`p = list 0.9`, `n = ints 1..4096`, `k = n - 1`, cumulative,
with `around 0.9 -4..4` as the control), and the lesson for the siblings is "probability exactly
at a typed threshold of a kernel branch (0.9, 0.5, 0.1), `k` on the edge that makes the tail a
single power".

**Software x87 (the browser's route): 57 further rows**, on which it differs from AMD hardware and
therefore from Excel (the chunks verify on AMD hardware). 39 are masses and 18 cumulative; 18 are
1 ulp, 7 are 2 to 4 ulp and 32 are 5 to 1,024 ulp; 17 of the 57 are at `p = 0.346`. The first is
`BINOM.DIST(1, 8, 0.156, FALSE)`: Excel and AMD hardware `3fd85dcd8dbfb1f0`, software x87
`3fd85dcd8dbfb1f1`. The 57 indexes are in `~/codex-runs/fsf2/w/se-soft-vs-hard-indexes.json`; the
recipe and an index re-create each row. They belong with dc-d24r4.
