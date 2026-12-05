# Smart-fuzzer plan: the generator batch level

Planning round 1 of 2, lane fsf1, 2026-12-05. Requested by the owner on 2026-12-05. This is a plan
for review; nothing here is built yet. Companion files outside the repository: the proposed bead
tree (`~/codex-runs/fsf1/beads-proposed.md` on dna-koderbot) and the measurement scripts
(`~/codex-runs/fsf1/w/`).

## 1. The decisions, in short

1. **Two levels, kept apart.** The steered fuzzer we have stays as the discovery level: it is
   adaptive, small, and finds regimes and frontiers. The new level is the **generator batch**: an
   open-loop, deterministic enumeration of millions of invocations of one function, where every
   invocation is a pure function of (recipe, index). The two levels feed each other and are never
   added together in a score.
2. **No new Excel route is needed to start.** Touchstone's bulk route already is a worksheet grid
   (one Value2 rectangle of arguments, one filled formula column, one calculation, one read-back).
   Measured from this Linux host today: 1,000,000 BINOM.DIST calls in 13.3 s (75,000 calls per
   second), and the grid answers equal single-call answers bit for bit on every row tested. The
   50 to 550 calls per second in the playbook is what the steered loop achieves, not what Excel or
   Touchstone can do.
3. **A recipe language, `dnacalc-gen/1`.** A batch is a few lines of text: named axes (integer
   ranges, decimal-typed grids, dyadic grids, ulp walks, binades, counter-based random draws,
   derived variables), a space built from products, zips and samples, and a call template. Every
   node has a length and an `at(index)` function, so (recipe, index) reconstructs any invocation
   on any platform. Recipes are self-contained; hints and domain specs are used to draft them and
   are not read at run time.
4. **Chunk digests instead of readings.** A batch is cut into chunks of 65,536 invocations. For
   each chunk we keep a 128-bit digest of Excel's answers, with the recipe id, Excel build and CPU.
   The digests and the listed discrepancies together let any of our platforms (Linux, Windows,
   wasm in a browser, the soft-x87 build, later macOS) check every invocation against Excel offline
   and get an exact discrepancy count. Excel is asked again only for chunks that differ. No
   matching reading is stored: 12.6 million invocations are 193 chunks, a few KB of digests.
5. **One honest unit: the invocation, with its shape.** A batch line reads, for example,
   "BINOM.DIST: 12.6 million invocations in 5 generator batches, 3 discrepancies, Excel
   16.0.20625 on Ryzen 7 4800H". It is reported apart from the corpus headline and apart from the
   function bank. Every batch carries a one-line claim of what it enumerates (exhaustive over a
   named finite set, or sampled from a named distribution). No percentage of the input space is
   ever shown.
6. **Detection power is the measure of a generator set, not its size.** A function's batches are
   accepted when they rediscover that function's past defects: the engine at the commit before
   each past fix is checked offline against the stored digests and must show discrepancies. A
   past defect no batch detects means a generator is missing.
7. **Diamonds have a fixed path.** Every discrepancy is re-asked singly, banked as a discrepancy
   row, clustered, explored by the existing patient-zero, boundary and fractal tools, and turned
   into a small **diamond recipe** that is the fix's closing test and stays as a standing batch.
   The rule a fix teaches is written once as a **lesson** (a recipe template keyed by argument
   kind and kernel helper) and instantiated for every sibling function.
8. **Process stays light.** Nothing is added per commit. A lane that changes a kernel runs that
   function's batches offline before it closes its bead. Keepers verify all batches offline at
   night. Batches run live when a recipe is new or changed, when a chunk differs, and when the
   Excel build changes.

## 2. Why this shape

### 2.1 The lopsided scope, measured

The owner's example was "BINOM.DIST 23,761/23,761, BINOMDIST 2,113/2,113, BINOM.INV 382/382". Two
facts show how little such a line says.

- The steered fuzzer's own BINOM.DIST cases are mostly outside the function's domain. A local dry
  run of 50,000 cases gave 35,074 `#NUM!` predictions and 14,202 numbers (28%). The generic
  regions sample signs, magnitudes and types, which is right for finding error-path differences
  and wrong for measuring the numeric kernel.
- The last binomial defect was found by volume, not by the bank. Lane lx6 asked 100,000 fresh
  rows and found 88 misses (last-bit guide, "BINOM.DIST mass misses at large n"), while the bank
  stood near 71,042 of 71,359 (`docs/fuzz/order.tsv`). One miss in about 1,100 rows is invisible in a few thousand
  hand-picked rows and certain in a million.

### 2.2 Why open-loop

The steered fuzzer draws from one sequential random stream; what it keeps depends on local
ranking, on duplicates seen so far and, from the second round on, on Excel's answers
(`steer.rs:258`, `oracle.rs:2307`). That is what makes it good at discovery, and it is why its
cases cannot be addressed by index or re-created on another platform without replaying the whole
run. A batch gives up adaptivity and gets four things in return: random access, offline checking,
cross-platform checking, and counts that mean the same thing every time they are quoted.

### 2.3 Why digests

The storage rule (dc-ztvv.26.7) says: store recipes, seeds and versions, never matching readings.
A digest keeps to that rule and still makes the readings verifiable. If our engine reproduces a
chunk's digest, then our answers are Excel's answers for all 65,536 invocations, shown without
Excel and without a stored value. If it does not, the stored discrepancies explain the chunk or
they do not, and only in the second case is Excel asked. The same digests compare two Excel builds
or two Excel CPUs chunk by chunk, and compare our own platforms with each other. Section 5 gives
the exact procedure.

### 2.4 How this keeps the last-bit guidelines

| Guideline | Where the plan holds it |
|---|---|
| Probe the shape first; fit constants once the shape is known | A batch is a mapping instrument. Its output is where discrepancies sit by axis and by our own code path. Diamond exploration (section 7) reports sensitivity per axis, edges and periods before anyone writes a hypothesis. |
| A match percentage is no training signal | Batches and digests test a finished candidate and list what it gains and loses. They are never the objective of a search: no tool in this plan tunes a constant against batch counts or digests. Candidates are separated by frozen rows on which they differ (guide entries 44 and 66), which the batch level helps to find. |
| Bit-match Excel always, including its oddities | Comparison is bitwise through the one verdict path, with typed errors. There is no tolerance anywhere. A typed refusal by our engine counts as a failure. |
| Re-check sampled last-bit mismatches on real Excel | Every discrepancy is re-asked singly and in serial order on the worker with multithreaded calculation off before it is banked (guide entry 39). |
| The CPU and Excel build are part of every answer | A manifest belongs to one Excel environment (file version, CPU, bitness, calculation settings). Every report line names it and names our platform and x87 backend. |
| Landing rule: zero losses is not a veto | Offline verification lists rows lost and gained by a change, with the batch reference of each, so the lane can classify the losses and give each cause an owner. |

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

batch binom.dist/large-n-sampled
  claim  sampled: n log-uniform in [2^7, 2^31), k within a few sd of the mode, p uniform 53-bit
  call   BINOM.DIST(k, n, p, cum)
  call   BINOMDIST(k, n, p, cum)
  n    = floor(loguniform 2^7..2^31)
  p    = uniform 0..1
  d    = randint -64..64
  k    = clamp(floor(n * p) + d, 0, n)
  cum  = list FALSE TRUE
  space  sample 4000000 of (n, p, d, cum) seed 1
```

A batch has a name, a claim line, one or more call templates, axes and one space expression. Each
(batch, function) pair is one run with its own count. The first batch above enumerates
2,145 x 1,001 x 2 = 4,294,290 invocations per function in nine lines.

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
| Derived | `k = clamp(floor(n * p) + d, 0, n)` | Expressions over earlier axes with `+ - * /`, `floor`, `trunc`, `min`, `max`, `abs`, `sqrt`, `nextup`, `nextdown`. |

Frontiers found by the steered fuzzer enter as explicit hex centres with an ulp walk around them.

### 3.3 Spaces and index addressing

- `a * b` is a product; the first axis varies slowest. The index is split in mixed radix.
- A product whose inner axis depends on an outer one (`n * k` with `k = ints 0..n`) is ragged. The
  interpreter builds a prefix-sum table over the outer axis when it loads the recipe and finds the
  outer value by binary search. Outer axes of ragged products are limited to 2^24 values.
- `a & b` is a zip of axes of equal length.
- `sample N of (...) seed S` has length N. For index `i`, every independent axis draws its own
  position from the counter generator, and derived axes are then computed. Sampling is with
  replacement; the tool reports the count of distinct invocations beside the total.
- `S1 + S2` concatenates spaces; the index ranges follow each other.

`len()` and `at(i)` are defined for every node, so chunk `c` is `at(c * 65536) ..` and any
invocation has the reference `gb:<batch id>:<function>:<index>`.

### 3.4 Determinism rules

- **Counter-based generator.** `mix(key, i)` is the SplitMix64 output function applied to
  `key + (i + 1) * 0x9E3779B97F4A7C15`. `key` is the first eight bytes of
  SHA-256("dnacalc-gen/1", batch name, axis name, seed). Ranges are reduced by a 128-bit multiply,
  never by rejection, so one draw is always one call. The existing Xoshiro stream in `rng.rs` stays
  for the steered fuzzer; a stream cannot be entered at index `i`.
- **Exact arithmetic only.** Recipes use operations that IEEE 754 defines exactly (`+ - * /`,
  `sqrt`, floor, bit steps) and Rust's correctly rounded decimal parsing. There is no `exp`, `ln`
  or `pow`: the playbook records that `powf` and `ln` differ by one ulp between glibc and ucrt.
  `loguniform` picks a random binade and a random mantissa, as `rng.rs` does today.
- **Value2-exact values only.** Excel's `Range.Value2` does not carry subnormals or -0. An axis
  that would produce one is a load error. These inputs stay with hand probes (open question 4).
- **Identity.** The batch id is the first 16 hex digits of the SHA-256 of the canonical recipe
  text (comments and spacing removed, the `gen 1` line included). Any change to the meaning of the
  language is a new version, and manifests name the version they were made with.
- **Golden vectors.** A committed table of (recipe, index, argument bits) is tested natively and
  in the browsers. That one test shows the generator is the same on every platform.

### 3.5 Relation to what exists

| Existing piece | What happens to it |
|---|---|
| Domain specs (`domain.rs`, `spec_gen.rs`) and hint files | Unchanged for the steered fuzzer. `cargo xtask fuzz batch draft --func F` writes a starter recipe from the merged spec and hints (integer ranges, specials, edges with ulp walks, relations as derived axes, error edges). A lane edits and commits it. Recipes do not read hints at run time, so a hint edit never changes a committed batch. |
| `recipe.json` (`dnacalc-fuzz-recipe/1`) | Stays the run record of a steered sweep. A batch run writes a manifest (`dnacalc-batch-manifest/1`, section 5.1) that reuses its provenance fields. |
| `rng.rs` helpers (`f64_to_compact`, `step_ulps`, `is_value2_exact`, `pow2_f64`) | Shared with the generator, which lives in a portable crate so the browsers can run it. |
| Regions of the steered fuzzer | Unchanged in the first rollout. Later the generic regions can take their Round 0 cases from recipes; that is noted as a simplification, not planned work. |
| Round prediction files | A batch needs none. The prediction is a function of (commit, recipe), and the frozen prediction is the list of our chunk digests computed before Excel is asked. |

Code placement: the interpreter, digest and manifest types go in `tools/calc-verdict` (portable,
already used by calc-func's browser tests); the runner goes in `tools/xtask-harness/src/fuzz/batch.rs`
and uses the existing Touchstone transport in `oracle.rs` and `judge_pair` in `cluster.rs`.
Recipes and manifests live in `crates/calc-func/batches/`.

## 4. Running batches against Excel

### 4.1 What Touchstone already does

`engines/excel/Program.cs` (lines 1147 to 1247) writes all arguments of a batch as one `Value2`
rectangle, assigns one R1C1 formula to the whole result column of a large group
(`=BINOM.DIST(RC[1],RC[2],RC[3],RC[4])`), calls `Application.Calculate()` once, reads results and
arguments back as one rectangle and marks any row whose input changed as unread. That is the grid
idea, already in service. The worker limit is 1,000,000 rows per batch and the protocol limit is
250,000 calls per group.

All three workers run on one machine: GOVERT-OMEN, AMD Ryzen 7 4800H (Family 23 Model 96), 16
logical CPUs, Excel 16.0.20625.20142. Workers w1 and w2 calculate on 4 threads; w3 has
multithreaded calculation off and serves serial requests. There is one Excel CPU today.

### 4.2 The route for the first rollout

The runner sends one chunk per request as one group at `bulk` priority, four in flight, and
compares each answer with the engine's as it arrives. Nothing in Touchstone, the broker or the
workers changes. Bulk work is shared between clients by estimated Excel time and never takes the
last worker, so single questions from other lanes are still answered.

Before a batch runs in full, the runner sends its first 4,096 invocations as a cost probe and
stops if the projected Excel time is over the recipe's budget. This matters for functions with a
search loop: BINOM.INV once hung the sweep (dc-ztvv.26.129), and six calls past their deadline in
an hour close a function to every lane (last-bit guide, traps). Recipes for such functions start
with bounded arguments and a measured cost ramp.

### 4.3 What must hold for a grid answer to equal the per-call answer

| Condition | Why | How it is shown |
|---|---|---|
| The function is pure in its cell arguments | Volatile, state-sensitive (WEEKNUM's registry), reference-reading (CELL, ROW, OFFSET, SUBTOTAL) and environment-reading functions answer differently by position or history | Batches are admitted for scalar-argument functions only; the Touchstone serial registry and the catalogue's parameter classes exclude the rest |
| Arguments are cells holding the exact doubles | A formula literal goes through Excel's decimal parser; a boolean or text literal can coerce differently from a cell | Numbers always travel through Value2 cells and are read back per row. A batch claims cell arguments. Literal forms (`S`, `B` tokens) are separate invocations in a recipe |
| The calculation thread does not matter | Excel's calculation threads could carry different floating-point control state | Each batch re-asks a fixed sample of chunks with `order=serial` on w3 (multithreaded calculation off, one `Range.Calculate` pass) |
| Row position and neighbours do not matter | Formulas are relative; a shared sheet could leak state | Reversed order and mixed-function requests give the same bits (measured below); Touchstone's own leakage check repeats one batch in a hundred reversed on another worker |
| Precision as displayed off, manual calculation, iteration off, General format | These change stored values or results | They are fields of the environment entry, which the manifest pins by `env_id` |
| A fresh session agrees with a long-running one | State inside one Excel process | Touchstone's daily repeat in a fresh Excel; a batch re-run after a worker restart must reproduce the digests (round 2 measures this) |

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
  differs from ours. This is the fastest design, and the one to build if catalogue-wide runs
  prove too slow: 500 functions at 10 million invocations each is 5 x 10^9 calls, about 18 hours
  of bulk time at 75,000 per second. It needs the Rust generator callable from the C# worker so
  that there is still one generator. It is the last milestone, built only on measured need.
- **Running the runner on the Windows machine** against the broker's local endpoint. The service
  README records 200,000 to 270,000 calls per second locally for elementary functions. This is a
  configuration choice for the scheduled runs and needs no new code.

## 5. Running batches on our side, on every platform

### 5.1 The manifest

One manifest per (batch, function, Excel environment), committed, a few KB:

```
format: dnacalc-batch-manifest/1
batch: {name, id, gen_version, recipe_file}      function      invocations      chunk_size: 65536
excel: {env_id, file_version, cpu, cpu_id, bitness, mt_calc, precision_as_displayed}
captured: {utc, engine_commit, engine_platform, x87_backend, profile}
counts: {asked, matched, mismatched, refused, unread, crashed}
audit: {serial_chunks, single_calls, differences}
digests: [one 128-bit digest per chunk; null while a chunk is incomplete]      root
diamonds: [{index, excel, ours_at_capture, reasked, cluster}]      (discrepancies only)
```

A chunk digest is SHA-256 over a header (format, batch id, function, chunk number) and then, per
invocation, the verdict path's result string (`0x3fefffff7996480b`, `error:Num`), cut to 128
bits. The arguments are not hashed; the recipe fixes them. Chunks with unread or crashed rows are
incomplete, are asked again, and count for nothing until complete.

### 5.2 Offline verification

For each chunk the platform computes its own answers and then:

1. For each listed diamond in the chunk it compares its answer with Excel's recorded answer. That
   classifies each diamond as still differing or now matching, exactly.
2. It replaces its answers at the diamond indexes with Excel's recorded answers and hashes. If the
   digest equals the manifest's, the chunk is verified: every other invocation equals Excel bit
   for bit, and the chunk's discrepancy count is the count from step 1.
3. If the digest differs, the chunk has an unexplained difference: a regression, or platform
   drift. Only this chunk is asked of Excel again (about one second), and the differing rows
   become new diamonds.

So a platform with no Excel gets an exact count whenever nothing unexpected changed, and an exact
list of chunks to ask when something did. A chunk with more discrepancies than the manifest lists
(a cap of 64 per chunk; the rest go to the evidence repository's bank rows) is marked dense and
is reported as differing until its cluster is fixed.

### 5.3 Platform drift

| Platform | Numeric route | How it runs batches |
|---|---|---|
| Linux x86_64 | Hard x87 on the host CPU, glibc | Full, by lanes and the keeper |
| Windows x86_64 | Hard x87 on the Ryzen that also runs Excel, ucrt | Full, by the Windows keeper |
| Native with `--features soft-x87` | The software x87 that wasm and ARM use | Full on Linux: the cheap stand-in for wasm and macOS numerics |
| wasm32 in Chrome and Firefox | Soft x87, the browser's binary64 | A browser test embeds recipes and manifests (small) and verifies a rotating sample of chunks within a time budget; a full run at milestones |
| macOS (later) | Soft x87 on ARM, Apple libm | Same command; no new design |

Drift shows as a chunk that verifies on one platform and not on another at the same commit. The
locating step needs no Excel: the differing platform writes its answers for that chunk (512 KB),
and the reference platform diffs them against its own. Each differing row is a drift diamond with
three values (platform A, platform B, Excel) and gets the same treatment as any diamond. This is
the first check that whole worksheet results agree between the soft and hard x87 backends; today
only operation-level tests compare them (`excel_numeric/mod.rs`, `soft87.rs`).

The debug and perf profiles are two more "platforms" in this sense. AGENTS.md already requires
equal counts between them before a performance change lands; equal chunk digests on the batches
is a stronger form of the same check and can replace the full-bank count comparison once batches
cover the affected kernels.

### 5.4 More than one Excel

A second Excel environment (a new build, or an Intel machine when one exists, dc-ymjf.7) runs the
same recipes and writes its own manifests. Two manifests of one batch are compared digest by
digest. For a chunk that differs, Excel's answers in the older environment are re-created from
our engine plus that manifest's diamonds, verified by the old digest, and compared row by row with
the new environment's answers. An Excel build that no longer exists therefore stays comparable.
This turns the build-drift recheck (dc-ymjf.3) into a routine batch run.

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
  small-exhaustive   4,294,290   exhaustive: every n <= 64, every k <= n, every 3-decimal p, both modes   0 discrepancies
  large-n-sampled    4,000,000   sampled: n log-uniform 2^7..2^31, k near the mode, p uniform            3 discrepancies (dc-xxxx)
  ...
  total: 12.6 million invocations in 5 batches, 3 discrepancies in 1 open cluster
  verified offline at <commit>: linux-x86_64, windows-x86_64, soft-x87 (all chunks); wasm32 Chrome, Firefox (64 chunks)
```

The numbers in this example are placeholders; the pilot produces the real ones. The Function Bank
gets one block per function with these lines, and `/status` gets one metric: total invocations,
total discrepancies, functions with at least one batch. Discrepancies are always shown as a count
beside the total, never folded into a rate that rounds to 100%.

### 6.3 What a batch claims and what it does not

A batch claims: for each of these N invocations, which anyone can re-create from the recipe and
an index, our engine at the named commit on the named platforms returned exactly the bits that
Excel of the named build on the named CPU returned from cell arguments, except the D listed.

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
   the function's past defects the batches rediscover. It is shown beside the totals as
   "detects 7 of 7 past defects".
4. Where kernels carry trace markers, the batch report lists invocations per route and names the
   routes no batch reached. That list, not a percentage, is the coverage statement. Its reader is
   the lane writing generators, and it decides where the next generator goes.

## 7. Diamonds

A discrepancy found by a batch follows one path. Steps 1 to 4 are automatic.

1. **Re-ask.** The runner asks the invocation again as a single call and in serial order on w3.
   Confirmed, it is a diamond. Not reproduced, it is an Excel flake, recorded for Touchstone's
   leakage list and counted apart. A batch with thousands of discrepancies re-asks a sample of
   each cluster, not every row.
2. **Bank row.** The diamond is written as a discrepancy row in the existing
   `dnacalc-witness-set/1` form with the id `gb:<batch id>:<function>:<index>`, harvested by the
   existing path, and listed in the manifest so offline verification can account for it.
3. **Cluster.** The existing cluster key (kind, severity bucket, feature signature) gains two
   parts: the route mask where the kernel has trace markers, and the stratum of each axis the
   diamond sits in. One cluster is one bead through the sweep's existing filing and dedupe path.
   Never one bead per diamond.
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
   tests) and the landing rule. The batch level adds one tool to this work:
   `batch diff` runs two engine variants over a batch offline and returns the invocations on which
   they differ, which is guide entry 66 as a standing command.
6. **Close.** A cluster closes when its diamond recipe runs live with no discrepancy, the
   function's batches verify offline with every lost row listed and owned, and the sibling batches
   of step 7 have run. The diamond recipe stays as a standing batch: its cost is a few lines and a
   few digests.
7. **Teach the siblings.** The rule a fix teaches is written as a **lesson**: a recipe template
   with the function abstracted, keyed by argument kind (probability, count, rate, date serial)
   or by kernel helper (`bratio`, `atanh_tail`, `excel_exp_running`), with the origin bead named.
   Examples from fixes already made: complements `1 - p` that are inexact (probability arguments);
   intermediates that cross `DBL_MIN` and come back (guide entries 32 and 34); integer limits near
   `2^16` and `2^31` (entry 36); extended-precision products on a binary64 tie (entry 64). The
   planner instantiates each lesson for every function it applies to, found as patient-zero finds
   siblings today (`kernel_file` and `family` in `order.tsv`, argument kinds from the specs). The
   same edge goes into the hint file so the steered fuzzer knows it too. This is how a case found
   in one function is looked for in the others, now and in every later run.

## 8. Process structure

### 8.1 Who runs what, and when

| Event | Action | Excel needed |
|---|---|---|
| A recipe is added or changed | Run it live; commit recipe, manifest and status line | Yes |
| A lane changes a kernel or a shared numeric helper | `cargo xtask fuzz batch verify --touched` offline before closing the bead; quote the lines in the close note | Only for chunks that differ |
| Every night (keepers, Linux and Windows) | Verify all batches offline; a new unexplained chunk is a keeper finding | Only for chunks that differ |
| Milestone sweep | Browser verification of a larger chunk sample | No |
| The Excel build changes (a new `file_version` in the environment entry) | Re-run all batches live; report chunks whose digests changed | Yes |
| A cluster is fixed | Run its diamond recipe live; run sibling lesson batches | Yes |

Nothing here runs per commit, and `cargo xtask check` is unchanged.

### 8.2 How it fits the existing machinery

- **Sweep scheduler (dna-firehorse).** It keeps running discovery sweeps. It gains a second job
  type, a batch job (a recipe and a chunk range), run at bulk priority between sweep passes and
  resumable per chunk. Frontiers and textures the sweep finds are promoted into recipes as
  explicit centres with ulp walks.
- **Cluster triage.** Unchanged in order and rules. Intake improves: a cluster from a batch
  arrives with its sensitivity report and diamond recipe.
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
   compared by digest.
4. The debug-against-perf count comparison can use batch digests once the affected kernels have
   batches.
5. Routine replay of the full bank (892 s in 8 shards, per `docs/design/witness-bank-tiers.md`)
   shrinks as archive rows are covered by batches.
6. The `--audit-bank` retention planner can mark a row "covered by batch X" instead of writing a
   re-creation command per row.
7. The stray scratch probe `crates/calc-func/tests/zz_scratch.rs` (not wired into the integration
   target) is replaced by `cargo xtask fuzz batch show <reference>`, which prints the arguments,
   our answer and, with `--ask`, Excel's.

Every artefact has a reader and a decision:

| Artefact | Reader | Decision it changes |
|---|---|---|
| Recipe | Lanes, reviewers | What is enumerated; reviewed like code |
| Manifest | The verify command, keepers | Which chunks to ask Excel again |
| `batch-status.tsv` | Owner, the public pages | How far to trust a function |
| Diamond report and recipe | The fixing lane | Where the defect is, and when the bead may close |
| Lesson | The batch planner | Which siblings get which batches |
| Route list | The generator author | Where the next generator goes |

## 9. The pilot: the binomial family

### 9.1 Generators

All seven functions share `crates/calc-func/src/ported/discrete_dist.rs`. The counts below are per
function and are computed from the axes; a recipe file of about 120 lines holds the whole family.

**BINOM.DIST and BINOMDIST** (arguments `k, n, p, cum`):

| Batch | Axes | Invocations |
|---|---|---:|
| small-exhaustive | `n` 0..64, `k` 0..n (2,145 pairs), `p` 0.000..1.000 step 0.001, both modes | 4,294,290 |
| dyadic-p | `n` 1..256, `k` in {0, 1, n/4, n/2, n-1, n}, `p = j/1024` for j 0..1024, both modes | 3,148,800 |
| large-n-sampled | `n` log-uniform 2^7..2^31, `k` within 64 of the mode, `p` uniform 53-bit, both modes | 4,000,000 |
| p-edges | `p` in ulp walks of ±64 around 0.1, 0.5, 0.9, 2^-52, 2^-53, the smallest normal, 1 - 2^-53 and 1 (about 1,000 values); 72 values of `n`; 7 positions of `k`; both modes | about 1,000,000 |
| truncation-and-errors | Non-integer `k` and `n` one ulp either side of integers, negatives, `k = n + 1`, `n` around 2^31 - 1, `p` one ulp outside [0, 1] | about 200,000 |
| **Total per function** | | **about 12.6 million** |

**BINOM.INV and CRITBINOM** (arguments `n, p, alpha`):

| Batch | Axes | Invocations |
|---|---|---:|
| small-exhaustive | `n` 1..32, `p` 0.01..0.99 step 0.01, `alpha` 0.001..0.999 step 0.001 | 3,164,832 |
| exact-steps | `p = 1/2`, `n` 1..16, `alpha = j/2^n` for every j (the exact cumulative steps), each with -1, 0, +1 ulp | 393,258 |
| sampled | `n` log-uniform 64..4096, `p` uniform, `alpha` uniform and log-uniform toward 0 and 1 | 2,000,000 |
| edges-and-errors | `alpha` and `p` at 0, 1 and one ulp inside; `n = 0`; non-integer `n` | about 100,000 |
| **Total per function** | | **about 5.7 million** |

`n` stays at or below 4,096 until a cost ramp (64 calls each at `n = 2^12, 2^14, ...`) has shown
what larger `n` costs in Excel and in our engine.

**BINOM.DIST.RANGE** (`n, p, s, [s2]`): every `0 <= s <= s2 <= n` for `n` 1..40 (12,340 triples)
times `p` 0.00..1.00 step 0.01 gives 1,246,340; the three-argument form adds 86,860; a sampled
batch adds 1,000,000. About 2.3 million.

**NEGBINOM.DIST and NEGBINOMDIST** (`f, s, p, [cum]`): `f` 0..64, `s` 1..64, `p` 0.005..1.000 step
0.005, both modes gives 1,664,000 (832,000 for NEGBINOMDIST, which has no mode); a sampled batch
of 2,000,000; edges about 100,000. About 3.8 million and 2.9 million.

The pilot total is about 46 million invocations in 27 (batch, function) runs.

Three of these functions have open work today (BINOM.DIST.RANGE tail rows under dc-7me49,
NEGBINOM.DIST under dc-j9k.821, BINOM.DIST masses under dc-ymjf.2.25), so the pilot is expected to
find discrepancies. That is the point of running it.

### 9.2 Time per run

| Side | Rate | Pilot total (46 million) | Basis |
|---|---|---|---|
| Excel through Touchstone, from Linux | BINOM.DIST 75,000 per second in 62,500-call chunks; 20,000-call requests: BINOMDIST 27,000, BINOM.DIST.RANGE 32,000, NEGBINOM.DIST 38,000, NEGBINOMDIST 40,000, CRITBINOM 17,000, BINOM.INV 13,000 | About 25 minutes | Measured today, section 10 |
| Our engine, one core, dev profile, through the steered fuzzer's path | At least 9,000 cases per second including steering, ranking and JSON output | About 85 minutes on one core; about 7 minutes on 12 cores if it scales | Measured today on a host at load 32; the batch evaluator itself is not built, so this is a floor |
| Our engine, perf profile, and wasm | Not measured | | Round 2 |

### 9.3 Acceptance numbers

The pilot is accepted on properties of the machinery. The discrepancy count is a result to
report, whatever it is.

1. **Generator determinism.** Golden vectors pass natively on Linux and Windows and in Chrome and
   Firefox. Sequential expansion equals `at(i)` for every index of every pilot batch.
2. **Excel reproducibility.** Every pilot batch run twice gives identical digests for every
   chunk, with the second run after a worker restart.
3. **Grid audit.** For every (batch, function) run, at least 2 chunks re-asked serially on w3 and
   at least 32 single calls, with 0 differences.
4. **Offline verification on four platforms** (Linux, Windows, soft-x87, wasm sample) gives the
   same discrepancy count, or every difference is listed as a drift diamond with a bead.
5. **Detection power.** For each binomial fix of the last weeks (dc-j9k.76 at `db99120f6`, and
   the cluster fixes dc-j9k.747 to .749, .763, .783, .765 to .767, .590, .591), the engine at the
   fix's parent commit is checked offline against the pilot manifests. Target: every one of them
   shows discrepancies in at least one batch. A fix no batch detects gets a new generator, and the
   check is run again.
6. **A planted difference is found.** One answer flipped by a test hook is reported at its exact
   index, and the chunk digest fails on every platform.
7. **Diamonds are handled.** Every discrepancy is re-asked, banked and clustered; each cluster
   has a bead, a report and a diamond recipe.
8. **Storage.** Recipes, manifests and status for the family stay under 200 KB, and
   `--verify-storage` finds no matching reading.

## 10. Measurements made in this round

All on 2026-12-05 from dna-koderbot through `~/.excel-service/excel.sock`, against Excel
16.0.20625.20142 on GOVERT-OMEN (Ryzen 7 4800H), environment `00851215b6f4` (w1, w2, 4 calculation
threads) and `39fb1b4d1cf4` (w3, multithreaded calculation off). The scripts are throwaway Python
in `~/codex-runs/fsf1/w/`. Only digests and counts were kept; no reading was stored.

| # | Question | Command | Result |
|---|---|---|---|
| 1 | Bulk rate for BINOM.DIST | `python3 m2.py 10000`, `100000`, `250000` | 10,000 calls in 0.97 s; 100,000 in 1.57 s (63,700 per second); 250,000 in 3.85 s (65,000 per second); all numbers; w1 and w2 shared the work |
| 2 | Rate at a million, and do digests repeat | `python3 m5.py run1`, `python3 m5.py run2` | 1,000,000 calls as 16 requests of 62,500, four in flight: 13.25 s and 13.30 s (75,000 per second). 16 of 16 chunk digests identical between the runs. Request JSON 76 MB, answers 16 MB of hex |
| 3 | Is the grid answer the per-call answer | `python3 m3.py` (20,000 calls) | Repeat: 0 of 20,000 differ. Reversed row order: 0. `order=serial` on w3 with multithreaded calculation off: 0. 300 of the calls asked one per request: 0 (75 s, 4 calls per second). 2,000 of them as one-call groups mixed with GAMMALN rows: 0 |
| 4 | Cost of the rest of the family | `python3 m4.py 20000 2000` (20,000 calls each, `n` below 2,000) | BINOM.INV 12,700 per second; CRITBINOM 16,800; BINOM.DIST.RANGE 31,900; NEGBINOM.DIST 38,300; NEGBINOMDIST 40,000; BINOMDIST 27,400 |
| 5 | Our side, and what the steered generator produces | `cargo xtask fuzz --func BINOM.DIST --dry-run --budget 50000 --round-size 25000 --frontiers 0 --fractal-depth 0 --max-textures 0 --out <dir>` | 50,000 cases generated and evaluated in 5.5 s wall once built. Predictions: 35,074 `#NUM!`, 14,202 numbers, 724 other errors |
| 6 | Where the workers run | Environment entries from the service hello | One machine, one CPU model, three workers as described in section 4.1 |

What was not measured, and is therefore not claimed: our engine against Excel on a batch (no
batch evaluator exists yet); the engine's rate in the perf profile and in wasm; Excel digests
across a worker restart or across days; the cost of BINOM.INV at large `n`; the share of the
13 seconds per million that is Excel calculation and not transport.

## 11. Rollout

Each milestone is sized for one lane run and ends with something that can be shown working.

| # | Milestone | Output | How it is shown to work | Needs |
|---|---|---|---|---|
| 1 | Generator language | `dnacalc-gen/1` parser and interpreter in `tools/calc-verdict` (portable): axes, spaces, `len`, `at`, canonical text, batch id. `cargo xtask fuzz batch expand <recipe> --index a..b` | Golden vectors and the sequential-equals-indexed property test, native and in both browsers; the binomial recipes load and report the counts of section 9.1 | Linux; browsers for the wasm test |
| 2 | Offline evaluator | `batch eval`: our engine over a recipe in chunks, in parallel, each chunk in a watched child process; chunk digests; rate report | Two runs give equal digests; dev, perf and soft-x87 digests compared and every difference listed; rates for the pilot recorded | Linux |
| 3 | Live runner and manifest | `batch run`: cost probe, chunk requests at bulk priority, comparison through `judge_pair`, grid audit, re-ask of discrepancies, resumable manifest | `small-exhaustive` for BINOM.DIST run twice with equal digests; the planted difference found at its index; `--verify-storage` passes | Touchstone (real Excel), from Linux |
| 4 | Verification on every platform | `batch verify` (native, soft-x87) and the browser test over embedded recipes and manifests; `batch locate` for a differing chunk | The same counts on Linux, Windows, soft-x87 and the browser sample for the milestone 3 batch; a planted drift (one kernel constant changed under a test feature) is located to its rows without Excel | Windows machine; browsers |
| 5 | Diamonds | Bank rows from manifests, cluster key with route and axis stratum, patient-zero hand-off, diamond report and diamond recipe, bead filing through the sweep's path | A discrepancy cluster from the pilot (or the planted one) goes from manifest to bead with report and recipe; closing check runs the diamond recipe live | Touchstone |
| 6 | Trace markers for the family | `trace::hit` markers for the regimes of `discrete_dist.rs` and the arms of `bratio`; route counts in `batch eval` | Route table for each pilot batch; routes no batch reaches are listed | Linux |
| 7 | The binomial pilot | The family's recipes, live runs, manifests, the detection-power check against past fixes, a pilot report | Acceptance numbers of section 9.3, each from tool output | Touchstone; Windows machine for criterion 4 |
| 8 | Accounting | `batch-status.tsv`, the Function Bank block, the `/status` metric, the paragraphs for AGENTS.md and the playbook | The pages show the pilot's lines with claims; the corpus and bank numbers are unchanged | Linux |
| 9 | Lessons and scheduling | Lesson files with origin beads, the planner that instantiates them for siblings, batch jobs in the sweep scheduler, the keepers' nightly verify | Lessons from the binomial fixes instantiated for the hypergeometric, Poisson and beta siblings and run; one nightly verify on each keeper | Touchstone; both keepers |
| 10 | Catalogue expansion | `batch draft` from specs and hints; recipes for the scalar numeric families in `order.tsv` order; the bank-tier decision applied | Batch lines for the next 30 functions; archive rows of covered functions out of routine replay, with the list recorded | Touchstone |
| 11 | Worker-side generation (only if milestone 10 shows the need) | A Touchstone protocol extension: recipe and index range in, digests out, values only for differing chunks | Equal digests to the client-side route on the pilot; measured gain | Windows machine; a Touchstone change agreed with its owner |

Milestones 1 to 3 are a strict sequence. After 3, milestones 4, 5 and 6 can run in parallel
lanes; 7 needs 3 to 6; 8 and 9 follow 7; 10 follows 8 and 9.

## 12. Open questions and risks

1. **Do digests of matching answers fit the storage rule?** A digest cannot be turned back into
   a value, and 12.6 million invocations cost a few KB. *Recommendation:* yes; add one sentence
   to dc-ztvv.26.7 saying digests are provenance, not readings.
2. **May archive rows leave routine replay once batches cover a function?** *Recommendation:*
   yes, function by function, only after the detection-power check passes for that function, with
   the list of rows recorded and nothing deleted from the evidence repository. Owner decision.
3. **Is Excel reproducible at this scale across sessions and days?** Two runs of a million agreed
   within one session. A worker restart, a day's gap and a different worker mix are untested.
   *Recommendation:* round 2 runs a 4-million batch three times across a restart. If a chunk ever
   differs between runs, that is a finding about Excel to investigate before any batch count is
   published.
4. **Subnormals and -0 cannot be sent through Value2.** They are outside every batch.
   *Recommendation:* say so in each claim where it matters, and keep these inputs with sheet-case
   probes that scale a cell in-sheet (guide entry 51 uses the function's own free arguments).
5. **Reference, array and text-heavy functions.** The first version covers scalar arguments
   (numbers, booleans, text and blanks through cells). *Recommendation:* add small arrays through
   the existing `aRxC` token when a family needs them; leave reference-reading functions to the
   steered fuzzer and the corpus until Touchstone evaluates ranges in bulk (dc-ztvv.26.11).
6. **One Excel CPU.** Every digest today would be AMD Zen 2. x87 transcendental results can differ
   on Intel. *Recommendation:* name the CPU in every line (already decided) and run the same
   recipes when an Intel Excel exists; no design change is needed.
7. **Load on Touchstone.** The pilot is about 25 minutes of bulk time, and bulk is shared fairly
   and never takes the last worker. A catalogue run is many hours. *Recommendation:* batch jobs
   run from the sweep host between sweep passes, never from several lanes at once, with the cost
   probe and a per-recipe time budget; the coordinator names a quiet window for the first full
   pilot run.
8. **Slow or endless calls.** A kernel loop on our side or a search in Excel can stall a chunk.
   *Recommendation:* evaluate chunks in a watched child process as the sweep worker does; bound the
   arguments of search-type functions until a cost ramp is measured; treat a deadline as a typed
   answer and stop the batch.
9. **Our rate in the dev profile.** If the evaluator is near the 9,000 per second floor, a nightly
   verify of a large catalogue is too slow in dev. *Recommendation:* verify in the perf profile
   once dev and perf digests are shown equal on the batches themselves; keep dev for the batches
   of touched kernels.
10. **Detection-power needs old engines.** Checking the commit before a past fix needs that
    engine under today's runner. *Recommendation:* export the old `crates/calc-func` sources into a
    scratch clone and build the runner against them; limit the check to recent fixes where the
    interface still fits; round 2 tries it on dc-j9k.76.
11. **The language could grow without end.** *Recommendation:* keep the algebra closed. A set
    that the language cannot express is written as an explicit list by a script kept in the
    research folder. A new axis kind needs two recipes that want it.
12. **Sampling repeats.** A sampled batch can repeat an invocation. *Recommendation:* report
    distinct invocations beside the total and use the distinct count in the status line.
13. **Chunk size.** 65,536 keeps manifests tiny and costs about a second of Excel per differing
    chunk. Dense discrepancy regions make many chunks differ. *Recommendation:* 65,536 by default,
    4,096 for functions slower than 5,000 calls per second, decided again after the pilot from the
    measured density.
14. **A count can go stale.** A status line is true for one engine commit. *Recommendation:* the
    line shows the commit it was verified at; the nightly verify moves it forward; the pages show
    the age.

## 13. What round 2 should do

1. Prototype the riskiest path end to end on one batch: `small-exhaustive` for BINOM.DIST
   (4,294,290 invocations) with a throwaway generator, the real engine and real Excel. This gives
   the first true batch line and the engine's rate in dev and perf.
2. Measure Excel reproducibility across a worker restart and on w3 for the same batch
   (open question 3).
3. Try the detection-power check on dc-j9k.76: build the engine at the parent of `db99120f6` and
   see which pilot batches show its 1-in-1,100 misses (open question 10).
4. Time one chunk in wasm with the soft x87 in a headless browser, to size the browser sample.
5. Write recipes for three unlike families (a rounding function, a date function, a solver such
   as RATE) to test whether the axis kinds and derived expressions are enough, and adjust the
   language before milestone 1 freezes it.
6. Run the BINOM.INV cost ramp with care (64 calls per step, watching the deadline budget).
7. Read the broker's batch log on Windows for the calculation share of the 13 seconds per
   million, to say how much milestone 11 could gain.
8. Review the manifest and digest definitions against a reviewer's attack: a chunk with both a
   listed diamond and a new difference, a recipe edit that keeps the name, an interrupted run,
   two lanes writing manifests for one batch.
