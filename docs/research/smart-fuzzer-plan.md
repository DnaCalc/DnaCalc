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
   Measured in round 1: 1,000,000 BINOM.DIST calls in 13.3 s (75,000 calls per second),
   the same digests on three runs, and grid answers equal to single-call answers on every row
   tested. Round 2 measured the same rate on 4,294,290 calls (74,500 per second) and asked about
   43 million calls in all. The 50 to 550 calls per second in the playbook were solver functions
   in small steered rounds, not the limit of Excel or Touchstone. Our own engine evaluates
   BINOM.DIST at 123,000 to 307,000 invocations per second on one thread, depending on the host.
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
   example, "BINOM.DIST: 11.8 million distinct invocations in 6 generator batches, 307
   discrepancies in 3 open clusters, Excel 16.0.20625 on Ryzen 7 4800H; engine at `7c50f128a` with
   hard x87 on AMD" (the preview of section 9.5). It is
   reported apart from the corpus headline and apart from the function bank. Every batch carries a
   one-line claim of what it enumerates (exhaustive over a named finite set, or sampled from a
   named distribution). No percentage of the input space is ever shown.
6. **Detection power is the measure of a generator set, not its size.** A function's batches are
   accepted when they rediscover that function's past defects: the engines from before and after
   each past fix are run offline over the batches and must differ on at least one invocation where
   Excel agrees with the engine after the fix. Measured in round 1 for the last binomial fix
   (dc-j9k.76), in detecting rows per
   million: a uniform sample 0, small probabilities sampled 10, a decimal grid of small
   probabilities 78, a batch constructed from the rule the fix teaches 39,614. Excel confirmed
   every detecting row it was asked (426 calls in all). Round 2 measured twelve past fixes
   (section 9.4): the planned batches see eight of them, and each of the other four needed one
   aimed batch of a few lines. Three of the twelve fixes also lost rows that no bank row showed.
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
   kind and kernel helper) and instantiated for every sibling function. Round 2 instantiated the
   one lesson we have for NEGBINOM.DIST: 24 discrepancies, all at the probability where the
   lesson's own fix had been needed in BINOM.DIST (appendix D, cluster F).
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
| Run, manifest | One batch for one function; the committed record of a run under one Excel key: chunk digests and listed rows |
| Excel key | A hash of the fields of an Excel that can change an answer: file version, CPU, bitness, calculation settings |
| Listed row | An invocation on which any of our platforms has ever differed from Excel, with Excel's answer |
| Platform class | Our numeric route and CPU: hard x87 on AMD, hard x87 on Intel, software x87 |
| Diamond | A confirmed discrepancy; its diamond recipe is the small batch that covers its neighbourhood |
| Lesson | A recipe template written from the rule a fix taught, applied to sibling functions |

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
nothing on the reference class: the hand-run million and the counter-generated uniform million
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
| Re-check sampled last-bit mismatches on real Excel | Every discrepancy is re-asked singly and in serial order on the worker with multithreaded calculation off before it is banked (guide entry 39). Done for the 13 rows of round 1 and the 9 of appendix C; the other preview rows wait for milestone 3. |
| The CPU and Excel build are part of every answer | A manifest belongs to one Excel key (file version, CPU, bitness, calculation settings). Every report line names it, and names our platform class. Section 2.1 shows why our side needs this as much as Excel's. |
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
| Joined axes | `cat(dec -2.000..2.000 step 0.001, pow10 -12..12 x 1 2.5 9.995)` | The values of the first axis followed by those of the second, under one name. Plain concatenation: a value in both parts appears twice, and `--check` reports it (section 12, question 12). |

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
- **Value2-exact values only.** Excel's `Range.Value2` does not carry subnormals or -0. The
  generator refuses to emit one, with an error that names the index. These inputs stay with hand
  probes (section 12, question 5).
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
| Arguments are cells holding the exact doubles | A formula literal goes through Excel's decimal parser; a boolean or text literal can coerce differently from a cell | Numbers always travel through Value2 cells and are read back per row. A batch claims cell arguments. Literal forms (`S`, `B` tokens) have no syntax in version 1 (section 3.5) |
| The calculation thread does not matter | Excel's calculation threads could carry different floating-point control state | Measured: 0 of 20,000 BINOM.DIST rows and 0 of 2,000 rows for each of the other six family functions differ between the 4-thread workers and w3; in round 2 two whole chunks of `small-exhaustive` asked with `order=serial` on w3 gave the digests of the 4-thread run. Each batch re-asks a fixed sample of chunks with `order=serial` on w3 |
| Row position and neighbours do not matter | Formulas are relative; a shared sheet could leak state | Measured: reversed order and mixed-function requests give the same bits. Touchstone's own leakage check repeats one batch in a hundred reversed on another worker |
| Precision as displayed off, manual calculation, iteration off, General format | These change stored values or results | They are fields of the environment entry and part of the Excel key (section 5.1) |
| A fresh session agrees with a long-running one | State inside one Excel process | Touchstone's daily repeat in a fresh Excel. Round 2: `small-exhaustive` run three times over 41 minutes gave equal digests on all 66 chunks; the hand-run million asked again about two hours after round 1, from another client host and with one chunk in flight instead of four, gave round 1's 16 digests. A client cannot see a worker restart directly; the worker's batch counter in each answer frame (`b`) starts again when its Excel is replaced, and the runner records it. The broker replaces a worker's Excel after 5,000,000 calls (`RECYCLE_CALLS`), so runs of this size cross fresh Excel instances as a matter of course: w1's counter fell from 1,687 to below 700 between the second and the third run, and to 1 before a later run. The third run is therefore a repeat in a fresh Excel |

The run log records this audit for each live run (serial chunks, single calls, differences). A
difference is not averaged away: the function is marked unsafe for grid evaluation, its batch
claims nothing,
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
  that there is still one generator. It is the last milestone (12), built only on measured need.
- **Running the runner on the Windows machine** against the broker's local endpoint. The service
  README records 200,000 to 270,000 calls per second locally for elementary functions. This is a
  configuration choice for the scheduled runs and needs no new code. It also puts the engine on
  Excel's own CPU, which section 5.3 needs.

## 5. Running batches on our side, on every platform

### 5.1 The manifest

Round 2 attacked the round-1 definitions (section 5.6) and changed them. A manifest is now a text
file of lines, one per (batch, function, Excel key), committed, a few KB. Its `run` line records
the run id it was captured with:

```
manifest dnacalc-batch-manifest/1
run      d0cc96f902d2354a  binom.dist/small-exhaustive  BINOM.DIST  invocations 4294290  chunk 65536
excel    <excel key>   16.0.20625.20142  "AMD64 Family 23 Model 96 Stepping 1, AuthenticAMD"  64-bit  precision-as-displayed off  manual  iteration off  1900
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
  then one line per invocation: its argument tokens, each led by its Touchstone kind letter. It
  names what Excel was asked, independent of how the recipe is written. The function is named by
  the manifest's `run` line and not hashed, so two functions that answer alike have equal chunk
  lines. Round 2 saw that this matters: Excel's BINOMDIST gives the 66 digests of its BINOM.DIST
  on `small-exhaustive`, and its CRITBINOM the 49 digests of its BINOM.INV (section 10, row 42).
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

At capture every chunk verifies for the capturing platform by construction, since each of its
differing rows is listed; so every listed value is covered by a digest from the start.

The one exception is a **dense** chunk, in which a capture finds more than 4,096 differing rows
(one in sixteen). Its rows are not listed, its count at capture goes to the run log and the
cluster's bead, and it is reported as unexplained until the cluster is fixed and the chunk is
asked again. A dense chunk hides any other difference inside it, so the limit is set high: it
exists to keep a broken regime out of the repository, not to save lines. The preview's worst
chunk has 250 differing rows (`p-edges`, chunk 13).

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
rows one by one, and two other mixes of 65,536 rows by hash), and chunk 0 of the hand-run million
gives Excel's digest in Chromium,
Firefox, node and bun. So the browser sample is sized as follows: the batch test builds
calc-func optimised (a profile override for that one test), verifies 8 chunks per browser in a
60-second budget, chosen by rotation from the chunks that the native software-x87 run has
verified, and always includes one chunk that holds a listed software-x87 row, with its expected
count asserted, so that the test is seen to count where it should. With the dev profile the sample
would be 2 or 3 chunks. Browser start-up
adds 2 to 10 s. The module is 3.9 MB (1.1 MB gzipped).

Each known source of drift has a pair of runs that isolates it: the C library (glibc against
ucrt) is Linux against Windows on the same CPU vendor; x87 against binary64 emulation is hard
against software on one host; contraction and vector code are the perf build against the
unoptimised one. Drift shows as a chunk that verifies on one class and not on another at the
same commit, and the locating step of section 5.2 needs no Excel. This is the first check that
whole worksheet results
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
| A chunk too full of differences | More than 64 listed rows made a chunk "dense" and unverifiable until its cluster was fixed, which hides any other difference in those 65,536 invocations | The preview's worst chunk has 250 differing rows, in two clusters | The limit is 4,096 rows a chunk, and a dense chunk is the stated exception (section 5.2) |
| An exhaustive batch that repeats invocations | Only sampled batches reported a distinct count | Three of this plan's own product recipes repeat: `p-edges` 972,918 rows for 865,654 invocations, PMT 384,000 for 372,480, TEXT 24,456 for 24,420 | `batch expand --check` counts distinct invocations for every batch and refuses the word "exhaustive" on a batch that repeats (section 12, question 12) |
| The function name inside the digest | Round 1 hashed the function into every chunk digest, so two functions could never be compared | Excel's BINOMDIST and CRITBINOM give the digests of BINOM.DIST and BINOM.INV on 66 and 49 chunks | The function is named by the manifest and not hashed; equal chunk lines across two functions are a finding that can be read off |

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
BINOM.DIST   generator batches   Excel 16.0.20625.20142 on Ryzen 7 4800H   engine 7c50f128a, hard x87 on AMD EPYC
  small-exhaustive   4,294,290   exhaustive: every n <= 64, every k <= n, every 3-decimal p, both modes     9 discrepancies (cluster A)
  small-p-decimal    1,486,448   exhaustive: p = j * 10^-6 for j 1..488, n 1..256, six k, both modes          0 discrepancies
  dyadic-p           3,122,150   exhaustive: p = j/1024, n 1..256, six k, both modes                          2 discrepancies (cluster B)
  uniform-control    1,000,000   sampled: n uniform 1..3,999, k uniform 0..n, p uniform, both modes           0 discrepancies
  ...
  total: 11.8 million distinct invocations in 6 batches, 307 distinct discrepancies in 3 open clusters; 5 past fixes detected
  other classes at 7c50f128a: software x87 66 in small-exhaustive (native, all chunks); browsers and hard x87 on Intel not yet run
```

These lines are measured (sections 2.1, 9.4 and 9.5) on the stand-in for the reference class;
the Windows run replaces "AMD EPYC" with the Ryzen. The total counts the six BINOM.DIST runs of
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
3. The quality measure of a function's generator set is detection power (decision 6): how many of
   the function's past defects the batches rediscover. It is shown beside the totals.
4. Where kernels carry trace markers, the batch report lists invocations per route and names the
   routes no batch reached. That list, not a percentage, is the coverage statement. Its reader is
   the lane writing generators, and it decides where the next generator goes.
5. Counts are of distinct invocations and distinct discrepancies, with the number of open
   clusters beside them. A draft of `p-edges` had 972,918 rows and 865,654 distinct invocations,
   and its 528 discrepancy rows were 269 invocations in two clusters.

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

### 8.1 Who runs what, and when

| Event | Action | Excel needed |
|---|---|---|
| A recipe is added or changed | Run it live; commit recipe, manifest and status line | Yes |
| A lane changes a kernel or a shared numeric helper | `batch diff` against the previous build and `batch verify --touched`, offline, before closing the bead; quote gains, losses and the lines in the close note. On a host that is not AMD the lane's own differences are "unclassified" until a reference host has verified | Only the rows that changed, and chunks that differ |
| Every night (keepers, Linux and Windows) | Verify all batches offline; a new unexplained chunk is a keeper finding. The Windows keeper's result is the reference class's. One keeper asks Excel again for a random 0.5% of all chunks and compares digests | The audit sample, and chunks that differ |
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
  deleted from the evidence repository. The coordinator adopted this on 2026-12-06; it joins
  dc-jkf7s and is reported to the owner, who may overrule it.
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
| `runs.jsonl` | Reviewers, keepers | Whether a manifest line came from Excel, and when Excel was last asked |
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

### 9.3 Acceptance numbers

The pilot is accepted on properties of the machinery. The discrepancy count is a result to
report, whatever it is.

1. **Generator determinism.** Golden vectors pass natively on Linux and Windows and in Chrome and
   Firefox. Sequential expansion equals `at(i)` for every index of every pilot batch.
2. **Excel reproducibility.** Every pilot batch run twice gives identical digests for every
   chunk, with new request ids. The report names the repeats between which the worker batch
   counters show a fresh Excel (the broker replaces one every 5,000,000 calls); round 2 saw one
   such repeat and 66 of 66 equal digests.
3. **Grid audit.** For every (batch, function) run, at least 2 chunks re-asked serially on w3 and
   at least 32 single calls, with 0 differences.
4. **Verification on every platform class.** The reference class (Windows on the Ryzen), hard x87
   on AMD Linux, hard x87 on Intel Linux, software x87 natively and the browser sample (8 chunks
   per browser) each end with 0 unexplained chunks, and every row that differs on one class only
   is listed with its classification and a bead. The Ryzen's and the EPYC's counts are compared
   and any difference between them is reported first.
5. **Detection power.** `batch power` reproduces the table of section 9.4 for the twelve fixes:
   every fix changes at least one invocation of the family's batches, with at least one gain
   confirmed by Excel (or, for a cost fix, the watch stops the engine from before it), and gains,
   losses and invocations wrong on both sides are listed. A fix no
   batch detects gets a new generator and the check is run again. The inverse functions get
   boundary batches from the drafting tool (section 9.4, last point).
6. **A planted difference is found.** One answer flipped by a test hook is reported at its exact
   index, and the chunk digest fails on every platform.
7. **Diamonds are handled.** Every discrepancy is re-asked, classified, banked and clustered;
   each cluster has a bead, a report and a diamond recipe.
8. **Storage.** Recipes, manifests and status for the family stay under 300 KB, and
   `--verify-storage` finds no matching reading.
9. **Distinct counts.** Every exhaustive batch has as many distinct invocations as rows, and the
   report gives distinct invocations, distinct discrepancies and clusters.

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
- **The acceptance sentence changes.** "Excel agrees with the fixed engine on the differing rows"
  is false for honest fixes. A batch set detects a fix when at least one differing invocation is
  a gain, and the report lists gains, losses and invocations wrong on both sides.
- **An integer-valued inverse needs boundaries the language cannot compute.** No BINOM.INV recipe
  saw dc-j9k.76's inverse side, including `alpha` within one double of `1 - p` at `n = 1`. To see
  a one-ulp change of the cumulative, `alpha` must sit on the cumulative's own steps, and a recipe
  may not call the engine. The route is a drafting tool: it takes a verified forward batch and
  writes our engine's answers for it as an explicit list of centres with `around ... -1..1`,
  naming the commit and the forward manifest in the recipe's claim. The values are ours, shown
  equal to Excel's by the forward batch's digests; they are not stored readings. Round 2 tried it
  by hand (section 10, row 43). Of 1,000,000 cumulative BINOM.DIST invocations with `p` on the
  complement midpoints, the engines before and after dc-j9k.76 differ on 134. The boundary batch
  drafted from those 134 (402 BINOM.INV invocations) differs on 134, and Excel agrees with the
  engine after the fix on all 134. A control drafted from 20,000 forward rows drawn at random
  (53,355 BINOM.INV invocations, every `alpha` on a step of the cumulative or one double beside
  it) has one differing invocation, also a gain, and no discrepancy at today's master. So every
  one of the twelve fixes now has a batch that sees it, and milestone 7 writes the boundary
  batches for BINOM.INV and CRITBINOM with the drafting tool.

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
| 30 | The language as a reference model | `w/gen/`: `python3 check2.py`, `full_check.py`, `golden.py`, `verify_golden.py` | Section 3.5. 26 batches, 28,273,821 rows expanded in about four minutes on four processes; 16 refusals fire; every count of this plan comes out |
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

## 11. Rollout

Final after round 2. Twelve milestones, each sized for one Codex lane run, each ending with numbers
that a tool prints. Where round 2 already produced a number by hand, that number is the lane's
oracle: the tool must reproduce it or the lane explains the difference. "Excel" in the last column
means Touchstone from a Linux host; "Windows" means a step on the machine Excel runs on, which a
Windows session does and reports back. Lanes that judge discrepancies run on an AMD host
(dna-firehorse), because only there is a difference an engine defect (section 7, step 2).

| # | Milestone | Output | Acceptance numbers | Needs |
|---|---|---|---|---|
| 1 | Generator language | `dnacalc-gen/1` parser and interpreter in `tools/calc-verdict` (portable), implementing the reference model's choices (section 3.5): axes, spaces, `len`, `at`, canonical text, batch id and run id, refusals. `cargo xtask fuzz batch expand <recipe> [--index a..b] [--check]` | The 275 vectors of `golden.json` and the 32 outputs of `golden-mix.json` pass natively and as wasm. The 26 batches have the golden lengths and ids, and the golden hashes of chunk 0 and of the whole batch over 28,273,821 rows. `at(i)` equals sequential expansion on every index of the ten batches `full_check.py` names (3.1 million rows). The 16 refusals fire. Expansion runs at 500,000 invocations per second or more on one thread | Linux. The browser run of the wasm test needs a host with chromedriver and geckodriver (the Windows sweep; dna-firehorse has neither) |
| 2 | Tokens, digests, evaluator, `batch diff` | The value token function with its property test against the verdict path; argument and answer digests (section 5.1); `batch eval` (our engine over a recipe, chunk by chunk, in parallel, each chunk in a watched child process, through the witness call path); `batch diff --a <build> --b <build>`, where a build is the working tree, a variant behind a test switch, or a commit exported to a scratch folder | Token equality equals verdict equality on a generated set of value pairs that includes both zeros, every error, booleans, text and blanks. `batch eval` gives equal digests on two runs, on 1 and 8 threads, and for dev and perf builds, on every pilot batch. `batch diff` between `2859bb3f0` and `db99120f6` returns 116 invocations of `small-p-decimal`, all at `p = 0.000222` in mass mode, and 0 of `small-exhaustive`; between `ea5d387d9^` and `ea5d387d9` it returns 1,815 of `dyadic-p`, 2,107 of `small-p-decimal` and 915 of `p-edges` (the recipes as they stand in `~/codex-runs/fsf2/w/gen/recipes/`). Hard against software x87 on an AMD host: 57 invocations of `small-exhaustive`. Rate recorded per function; BINOM.DIST at 100,000 per second per thread or more | Linux (AMD host for the software-x87 number) |
| 3 | Live runner and manifest | `batch run`: cost ramp, one chunk per request at bulk priority with four in flight, the Excel key, manifest lines written by atomic rename after each chunk, `runs.jsonl`, resume, `--again`, the grid audit (2 chunks with `order=serial`, 32 single calls), the single and serial re-ask of every discrepancy. No Touchstone change | `binom.dist/small-exhaustive` for BINOM.DIST: 4,294,290 invocations in 66 chunks, 64 `#NUM!` answers, and on an AMD host exactly the 9 listed rows of appendix C with those answers. `--again` reports 66 of 66 equal. A run killed after at least 20 chunks and resumed gives a manifest byte-identical to an uninterrupted one. A planted difference is reported at its index; a forged listed value is refused; two manifests with different listed sets merge by `normalize` to their union. The 13 rows of appendix B as a zip of four lists give 0 discrepancies on an AMD host. `--verify-storage` finds Excel answers for listed rows only | Excel; AMD Linux host |
| 4 | Verification on every platform class | `batch verify` (native hard and software x87), `batch locate` (against a verifying build, or by asking Excel), `batch-status.tsv` writer, the browser test over embedded recipes and manifests with calc-func optimised for that test | Linux AMD: `small-exhaustive` verifies 58 of 66 chunks as they are and 66 of 66 with listed rows, 9 discrepancies. Software x87 natively: 35 unexplained chunks, 57 rows located without Excel, then 66 of 66 and 66 discrepancies. Intel host (dna-koderbot): its extra rows located by asking Excel, listed, marked CPU differences. Browsers: 8 chunks per browser within 60 s, one of them holding a listed software-x87 row, with the expected count per chunk. **Windows:** `RUN-ON-WINDOWS.txt` first (the round-2 probe; it needs no tool from this plan), then `batch verify` in a Windows clone; the reference counts are recorded and compared with the EPYC's | Windows; AMD and Intel Linux hosts; a host with browser drivers |
| 5 | Diamonds: from listed row to bead | Bank rows from listed rows through the witness path, the extended cluster key, the patient-zero hand-off, the diamond report and diamond recipe, filing through the sweep's dedupe path, the closing check | The `p = 0.9` cluster of appendix C goes from 9 listed rows to one bead whose report states what round 2 found by hand: sensitive to `p` only at exactly `0x3feccccccccccccd` (0 of the 8 neighbouring doubles), only at `k = n - 1` in cumulative mode, 92 of the 512 values of `n` in 1..512. Its diamond recipe has those 92 discrepancies live, and the closing check refuses to close on it. The 57 software-x87 rows become clusters on dc-d24r4 and no engine bead | Excel; AMD Linux host |
| 6 | Detection power as a command | `batch power --fix <commit> ...`: export the engine before and after each fix, build both, `batch diff` over the function's batches, ask Excel a sample of the differing invocations, report gains, losses and invocations where both are wrong. The scripts of round 2 are the prototype (`build_old.sh`, `detect.py`, `detect_ask.py`) | The table of section 9.4 is reproduced: for each of the twelve fixes the same differing counts per batch, and Excel's verdicts on the sampled rows. Twenty-three exports built in 47 to 91 s each here; the command caches builds by the tree hash of the three crates | Excel; AMD Linux host |
| 7 | The binomial pilot | The family's recipes in `crates/calc-func/batches/` (from `~/codex-runs/fsf2/w/gen/recipes/`, with the batches section 9.1 still lacks), live runs, manifests for all seven functions, the pilot report | The acceptance numbers of section 9.3, each from tool output. The preview of section 9.5 sets what to expect: 825 discrepancy rows in 25.2 million invocations, in seven clusters, before any fix and before the legacy names are run | Excel; AMD Linux host; **Windows** for the reference counts |
| 8 | Accounting | `batch-status.tsv` as the source of the Function Bank block and the `/status` metric; the paragraphs for AGENTS.md ("Measure" and "Close") and the playbook; a "Generator batches" section in `docs/design/smart-fuzzer.md` that replaces this plan as the reference | The pages show the pilot's lines, each with its claim, its Excel and its platform class. Corpus and bank numbers are unchanged. No percentage of an input space appears anywhere. A stale line (verified at a commit that no longer verifies) is shown as stale | Linux |
| 9 | Trace markers and the route list | `trace::hit` markers for the regimes of `discrete_dist.rs` and the arms of `bratio`; route counts in `batch eval` | A route table for each pilot batch and the list of routes no batch reaches; no change of any digest with tracing off | Linux |
| 10 | Lessons, siblings, scheduling, keepers | Lesson files with origin beads, the planner that instantiates them for sibling functions, batch jobs in the sweep scheduler, the keepers' nightly offline verify and the 0.5% audit re-ask | The five lessons measured in round 2 (section 7, step 7), instantiated for every function with those argument kinds in `discrete_dist.rs` and its sibling kernels, and run. One nightly verify on each keeper; one audit re-ask with all digests equal | Excel; both keepers; **Windows** keeper |
| 11 | Catalogue expansion and the archive tier | `batch draft` from specs, hints and lessons; recipes for the scalar numeric families in `order.tsv` order; archive rows of a function out of routine replay once its detection-power check passes, with the rows listed and nothing deleted (coordinator decision of 2026-12-06, reported to the owner) | Batch lines for the next 30 functions; per function the detection-power line and the list of archive rows that left routine replay | Excel |
| 12 | Worker-side generation, only if milestone 11 shows the need | A Touchstone protocol extension: recipe and index range in, digests out, values only for differing chunks | Equal digests to the client-side route on the pilot; the measured gain over 75,000 calls per second | **Windows**; a Touchstone change agreed with its owner |

Order: 1, 2 and 3 are a strict sequence. Then 4, 5, 6 and 9 can run in parallel lanes. 7 needs 3
to 6. 8 and 10 follow 7. 11 follows 8 and 10. Fix lanes get their main tool, `batch diff`, at
milestone 2 and need nothing later to use it.

Two steps do not wait for any milestone: the Windows reference run of `RUN-ON-WINDOWS.txt`, and
the owners for the findings of this round (appendices B to D).

## 12. Open questions and risks

Decided since round 1 (coordinator, 2026-12-06): digests fit the storage rule, with the sentence
of section 2.4; archive rows leave routine replay function by function after that function's
detection-power check, listed, with nothing deleted, and the owner may overrule; no position on
the CPU question until the data is in.

1. **Is the EPYC the Ryzen?** Every "engine defect" in appendices C and D is a difference with
   hard x87 on an AMD EPYC (Zen 1). Excel runs on a Ryzen 7 4800H (Zen 2). The hand-run million
   says the two agree there (16 of 16 of Excel's digests), and nothing yet says they differ, but
   our engine has not run on the Ryzen. The Windows build also imports the C runtime's math
   library where the Linux build uses glibc's. *Recommendation:* run `RUN-ON-WINDOWS.txt` before
   any bead is filed from appendices C and D; it takes a minute and asks Excel nothing.
2. **What should the software x87 answer?** It is what browsers, ARM and macOS run. It differs
   from AMD hardware on 6 rows in the hand-run million and 57 in `small-exhaustive`, and on 5 of
   the first 6 it gives Intel's answer. *Recommendation:* its target is Excel's CPU vendor, so
   these rows are defects of that backend (dc-d24r4), reported on the software class's own line;
   the design question stays with dc-y7hz.
3. **What should the engine answer on a CPU that is not Excel's?** Twelve rows in a million on
   Intel. No position, as decided; they are the first rows for an Intel Excel (dc-ymjf.7).
4. **Is Excel reproducible at this scale?** Within what was measured, yes: three runs of
   `small-exhaustive` over 41 minutes with worker w1's Excel replaced before the third, the
   hand-run million about two hours after round 1 from another client host, and two chunks in
   serial order on w3 all reproduce the digests. Not
   measured: a day's gap and an Excel update. *Recommendation:* the
   keepers' nightly audit re-ask (0.5% of all chunks) is the standing measurement; a chunk that
   ever differs is a finding about Excel to investigate before any batch count is published.
5. **Subnormals and -0 cannot be sent through Value2.** They are outside every batch.
   *Recommendation:* say so in each claim where it matters, and keep these inputs with sheet-case
   probes that scale a cell in-sheet (guide entry 51).
6. **Reference, array and text-heavy functions, and literal arguments.** Version 1 covers scalar
   arguments through cells. *Recommendation:* add small arrays through the existing `aRxC` token
   and literal forms when a family needs them, as a language version; leave reference-reading
   functions to the steered fuzzer and the corpus until Touchstone evaluates ranges in bulk
   (dc-ztvv.26.11).
7. **Load on Touchstone.** Round 2 asked about 43 million calls in about thirteen minutes of bulk
   time, one process at a time, with no refusal, timeout or deadline event. A catalogue run is
   many hours. *Recommendation:* batch jobs run from one place between sweep passes, never from
   several lanes at once, behind the cost ramp. Lanes use `batch diff`, which asks Excel a few
   hundred rows.
8. **Slow or endless calls.** *Recommendation:* as section 4.2: the ramp, a watched child process
   for every engine chunk, and no automatic retry after a deadline kill. Round 2 saw the watch do
   its work: the engine from before dc-ztvv.26.129 did not finish 138 BINOM.INV invocations in
   40 seconds.
9. **Chunk size.** *Recommendation:* 65,536 by default; 4,096 for functions slower than 5,000
   calls per second in Excel. BINOM.INV at 0.1 ms a call is 6.5 s a chunk, inside the worker's
   deadline formula. Decided again after the pilot.
10. **Detection power needs old engines.** Round 2 built 23 exports back to 2026-11-26 with one
    probe source and no change for an older interface. Older commits may not fit. *Recommendation:*
    limit the check to fixes whose parent still builds under the runner, and for older fixes use
    their banked discrepancy rows as the test that a batch contains the regime.
11. **The language could grow without end, and it cannot compute a boundary.** *Recommendation:*
    keep the algebra closed and exact. A set it cannot express, such as the steps of a cumulative
    for an inverse function (section 9.4), is written by a drafting tool as an explicit list of
    centres, with the tool, the commit and the forward manifest named in the claim (tried by
    hand in round 2: section 10, row 43). A new axis
    kind needs two recipes that want it; `strat` and `mantissa` have none yet.
12. **Repeats.** A sampled batch can repeat an invocation, and so can a product: `p-edges` as
    drafted has 972,918 rows and 865,654 distinct invocations, because two of its ulp walks
    overlap. *Recommendation:* `batch expand --check` reports the distinct count for every batch;
    a batch labelled exhaustive with a repeat is refused, and its author moves or drops a centre
    until the walks are disjoint (the language is not changed for this); status lines count distinct
    invocations and distinct discrepancies.
13. **A count can go stale.** A status line is true for one engine commit. *Recommendation:* the
    line shows the commit it was verified at; the lane that changes a kernel refreshes it; the
    keeper reports when the committed line no longer matches what it computes.
14. **The probe is not the application's route.** Rounds 1 and 2 called `calc_func::invoke`
    directly; round 1 found it equal to the witness call path on 27,655 cases. *Recommendation:*
    the tools use the witness call path, and milestone 3's first check is appendix C's nine rows.
15. **Generators fitted to past fixes.** Detection power is measured against known fixes, and a
    batch written after reading a fix will find it. That is a regression test, and it is worth
    having, but it does not show that the set finds the next defect. *Recommendation:* quote
    separately how many fixes the batches planned before the check found (8 of 12 here) and how
    many needed a new batch (4); keep the uniform control and the sibling instances of every
    lesson; never tune a kernel constant against a batch count (section 2.6).
16. **Discrepancies of kind, not of bits.** 78 of the preview's rows are Excel answering
    `#DIV/0!` where we answer a number. A batch finds these as readily as last-bit rows, and they
    count the same. They are Excel's behaviour and the target.

## 13. What the reviewer should look at hardest

1. **The reference-class rule (section 7, step 2, and question 1).** Round 1 misfiled five rows
   because two backends agreed. Round 2's rule leans on one unmeasured step: that an EPYC stands
   in for the Ryzen. Is it right to call appendix C's nine rows engine defects before the Windows
   run, and is the rule "a host that is not AMD files no engine bead" workable for the lanes on
   dna-koderbot?
2. **Re-creating Excel's answers without Excel (section 5.2, step 4).** Listing a row by diffing
   against a build that verifies is what makes offline work possible, and it is the place where a
   mistake would write a wrong "Excel answer" into a committed file. The digest is meant to make
   that impossible. Check the argument: can a listed value be wrong and the chunk still verify?
3. **Who may write a chunk line (section 5.6, "digests made from our own answers").** The defence
   is one writer, the request ids in the run log, and a nightly 0.5% re-ask. Is that enough for
   the honesty rule "no golden file regenerated to force green", or should the Windows keeper own
   every manifest write?
4. **The Excel key (section 5.1).** Are the listed fields all that can change an answer? The
   service has shown environments with EUROTOOL.XLAM open and with different separators. A field
   missing from the key lets two different Excels share a manifest.
5. **Token equality equals verdict equality (section 5.1).** If the property test is weak, the
   digest becomes a second verdict path. Which values need care: signed zero, text case, error
   kinds, numbers that Excel returns as text?
6. **Argument digests against simplicity.** Binding chunks to arguments keeps 65 of 66 chunks
   alive after an edit and catches generator drift, at the price of a second hash and a token
   format that can never change within a version. Round 1 did not have it. Is it worth it?
7. **The size of milestone 3.** Runner, manifest, resume, audit and re-ask in one lane run. If it
   is too much, the cut is after the manifest: the grid audit and re-ask become their own lane.
8. **Detection power as acceptance (sections 9.3 and 9.4, question 15).** "At least one gain" is
   a low bar chosen because honest fixes lose rows. Is it the right bar for letting a function's
   archive rows leave routine replay?
9. **Boundary lists for inverse functions (section 9.4, last point).** A recipe that holds our
   own verified answers as centres is not a stored Excel reading in the letter of the rule. Is it
   in its spirit?
10. **What a number on the status page means.** Rows, distinct invocations, discrepancy rows and
    clusters all appeared in this round and differ (972,918 against 865,654; 528 against 269;
    825 rows in seven clusters). Section 6 should show distinct invocations, distinct
    discrepancies and open clusters, and nothing else.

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
vectors of milestone 1 are made from them. `batch expand --check` refuses their word "exhaustive",
which is the rule of section 12, question 12, doing its work on this plan's own examples.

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
recipe and an index re-create each row. They belong with dc-d24r4.

## Appendix D. The discrepancies of the pilot preview

Round 2, Excel 16.0.20625.20142 on Ryzen 7 4800H, engine `7c50f128a` with hard x87 on AMD EPYC.
Every row is in `~/codex-runs/fsf2/w/disc-pv-<batch>.jsonl` with its index, argument bits, Excel's
answer and ours; the recipes are in `~/codex-runs/fsf2/w/gen/recipes/`. Nothing is banked and no
row was re-asked singly except the nine of appendix C; milestone 3 re-asks and milestone 5 files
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
those around 2^-52 and 2^-53, so its 972,918 rows are 865,654 distinct invocations. A batch
labelled exhaustive must not repeat one; the expander now has to report the distinct count for
every batch and refuse a product that repeats (section 12, question 12).
