# The per-function test portfolio

**Design for dc-fxtnv**, written 2026-12-06 by lane fsp1 on owner direction of the same day. It
builds on [the smart-fuzzer plan](../research/smart-fuzzer-plan.md) (the recipe language, digests,
diamonds) and refines [the witness bank tiers](witness-bank-tiers.md) (what leaves routine replay).
Sections 3.4, 4.2 and 9.2 are measurements made for this document; their commands are in the
appendix. Everything else is a proposal until it is built. Excel was not asked for this document.

The owner's frame: each function gets an explicit corpus of individually held cases, chosen by the
smart fuzzer, which are "the canaries in the coal mine for any implementation change", and recipe
batches which "protect the last-bit claims". The dashboard shows depth and range for both. The
function library, its evidence and the Handbook are to last decades and serve the next ten
implementations in other languages, so the fixtures must be readable without our Rust.

## 1. Decisions

1. **Two layers, two jobs.** The canary corpus holds every kind of behaviour by a named case. The
   recipe batches hold last-bit agreement over stated sets of invocations. Neither is asked to do
   the other's job, and their counts are never added (plan section 6.1).
2. **Canaries are chosen by range, not by sampling.** A function has a declared list of cells
   (kinds and strata of each argument, relations between arguments, result classes, routes). The
   selector fills every declared pair of strata at least once and every numeric cell by a small
   quota, adds the protected history, and asks Excel for the cells nothing fills.
3. **The size follows from the function.** About 150 to 200 cases for ISEVEN, 200 to 300 for SIN,
   1,000 to 2,000 for BINOM.DIST, several thousand for TEXT. Not a fixed 1,000.
4. **Diversity is shown as four numbers:** rows, signatures, cells held of cells declared, and
   effective cells. They are computed from the fixture file alone by a versioned classifier.
5. **Rows leave routine replay only through the portfolio:** when the function's canaries hold
   every cell the leaving rows hold, its batches verify, and a replay over the function's own
   history shows that nothing the full bank saw goes unseen.
6. **One implementation, evidence per platform class.** The code never asks which processor it
   runs on. Evidence is kept per class (AMD reference, Intel, software x87). An Intel row that
   differs from the AMD reading is "awaiting an Intel Excel reading", in its own column, not a
   failure and not a pass.
7. **Fixtures are language-neutral and versioned:** the existing WitnessSet JSON with a canary
   profile, the `dnacalc-gen/1` recipes with their manifests, a specification and a reference
   reader in plain Python.
8. **The sweep is by family in the catalogue's priority order,** canaries first, because canaries
   need no generator language and seventeen of the top twenty functions still wait for one.

## 2. The two layers

| | Canary corpus | Recipe batches |
|---|---|---|
| What it is | Explicit cases, each held individually with its arguments, Excel's answer and the reason it is there | Generators (`dnacalc-gen/1`) that enumerate or sample millions of invocations, with digests of Excel's answers |
| Protects | Behaviour by kind: every argument kind and signature, every error and result class, every domain edge and regime, every past mismatch | Last-bit agreement over a stated finite set or distribution |
| Who notices what | Any implementation change that moves a behaviour fails a named case, on every platform, in seconds | A change that moves one answer in a million fails a chunk digest, and `batch diff` lists the rows |
| Never claims | Last-bit correctness of a region; a share of the input space; that a held cell is right everywhere inside | Anything outside its axes; typed, literal, array or reference forms it does not enumerate; behaviour inside a workbook |
| Size | 10^2 to 10^3.5 per function | 10^6 to 10^7 per function |
| Stored | The cases themselves, in the repository, reviewed as text | Recipes, seeds and digests; Excel's answer only where a platform class differed |
| Runs | Pinned prefix on every commit, natively and in the browsers; the whole corpus when a lane touches the function and nightly | Offline verification nightly and after kernel changes; live capture by the scheduled runner |

The layers feed each other. A discrepancy found by a batch becomes a diamond, and its cluster
representative and neighbourhood rows become canaries (plan section 7). A canary cell with
numeric risk gets a batch that sweeps it. A lesson learnt from a fix is instantiated as a batch
for every sibling and as one canary per sibling.

Section 3.4 measures why both are needed: explicit rows, however many, hardly see last-bit fixes,
and batches of numbers say nothing about a text argument.

## 3. How canaries are selected

### 3.1 Cells

Every row falls in exactly one cell: the tuple of the stratum of each argument and the stratum of
the result, extended by the function's own axes. A **signature** is the arity and the kind of each
argument.

| Axis | Strata | Known from |
|---|---|---|
| Argument kind and form | number, logical TRUE and FALSE, text (empty, numeric, other), blank cell, each error kind, omitted, array by shape (1x1, row, column, 2-D) and content kinds, range or reference by shape; literal against cell where the function coerces them differently | The row |
| Numeric argument | sign (negative, -0, +0, positive) x integrality (integer, half, fraction, beyond 2^53) x magnitude band (subnormal, near the smallest normal, below 2^-64, below 2^-16, below 1, exactly 1, below 2^16, below 2^31, below 2^53, below 2^64, huge, near the largest) | The row |
| Relations between arguments | Function-specific, from the domain spec and hints: for BINOM.DIST `k` against `n` (below 0, 0, `n - 1`, `n`, above `n`, near the mode, either side of it), the region of `p` (0, below 2^-12, below 0.5, 0.5, below 1, within 2^-12 of 1, 1, outside), the band of `n` (to 64, to 4,096, to 2^31, beyond) | The row and the function's cell list |
| Result | kind (number, text, logical, each error kind, array shape); for numbers the sign and class: zero, subnormal-adjacent, tiny, inside (0, 1), exactly 1, an exact integer, large, near overflow; a declared tie class where the function has one (ROUND at a decimal half, TEXT at a digit midpoint) | Excel's answer |
| Route | The kernel's route mask and iteration band where the kernel carries trace markers (`calc_func::trace`: RATE, IRR and YIELD today) | Our engine |
| History | Former mismatch, cluster representative, diamond neighbourhood, conflicting readings, lesson instance, Handbook note example, a usage signature from the corpus, sole witness of a past fix | The ledgers |

Three rules keep this honest and lasting:

- **The first four axes are computed from the row alone.** Any implementation in any language
  can recompute them. The classifier is small (the prototype is about 200 lines of Python) and
  versioned.
- **Route strata are a reason for selection, never an expectation.** A row chosen because it
  takes route R of our kernel is a good case for another implementation too, since routes follow
  the mathematical regimes, but the fixture records the route only in the row's `why`.
- **The cell list is declared per function and reviewed as text.** It lives with the function's
  hint file. A cell declared unreachable carries its reason (Value2 cannot carry a subnormal or
  -0, so those stay with the protected sheet-case probes).

### 3.2 Where candidates come from

The full bank; the steered fuzzer's sweep records; batch discrepancies with their neighbourhood
probes; cluster representatives (`tests/witnesses/fuzz_representatives/`); the worked examples of
Handbook notes; the argument signatures that real workbooks use for the function (the corpus
formula shapes); and, for a declared cell with no candidate, **a reading request**: the selector
has the steered fuzzer's region generators aim at the cell, freezes our prediction, and the inputs
go through the existing reading path (`cargo xtask witness read --inputs`, or Touchstone at bulk
priority). This is the smart-fuzzer plumbing the owner asked for: the fuzzer does not only find
discrepancies, it fills the map.

### 3.3 The selection

1. **Protected rows first:** every row of every small historical cluster (256 rows or fewer),
   every cluster representative, every conflicting reading, every Handbook example, every sole
   witness (section 5). For a wholesale historical defect (BINOM.DIST once had 38,335 failing rows
   of 70,349, ERF.PRECISE 367,196 of 613,943), the canary file takes a sample of the cluster
   stratified by cell, 256 rows at most, and the cluster's diamond recipe covers the region as a
   batch. All its rows stay in the active replay set (section 5); only the curated file is
   bounded.
2. **Pairs:** every declared pair of strata, across any two of the arguments and the result, is
   held by at least one row. This is what bounds the typed crossings: text in argument 2 with an
   error in argument 3 is one pair, not a product with every numeric stratum.
3. **Numeric cells:** every cell of the function's numeric axes is held by its quota: 1 where the
   behaviour is discrete (an error, an exact integer result), 2 for exact functions, 4 for
   functions with last-bit risk, 8 for a cell that a lesson, an open cluster or a past cluster
   marks.
4. **Deterministic choice:** inside a cell, the row with the lowest keyed hash of its identity
   (function, exact typed arguments, invocation facts) under the selection seed and classifier
   version. Two runs of the selector give the same file.
5. **Order:** rows are written in greedy order of new pairs held, protected rows first. The first
   120 are the pinned set that every commit runs natively and in the browsers. Today's pins are
   an evenly spaced sample and hold under half of their bank's own pairs (section 4.2).

### 3.4 What explicit rows see: two measurements

**Twelve past fixes.** The engine was built before and after each of the twelve binomial-family
fixes of plan section 9.4 (22 distinct builds), and the 84,131 distinct bank rows of the seven
functions whose arguments are numbers or logicals were evaluated with each. The 1,120 rows with
text, blank or error arguments (in BINOMDIST and NEGBINOM.DIST) were not replayed. Cells are
classifier v0, with the function axes for BINOM.DIST and BINOMDIST.

| Row set | Fixes seen, of 12 |
|---|---:|
| Full bank, 84,131 rows | 2, by the same single BINOMDIST row: `2a7f56825` moved it one unit and `79ef88b08` moved it back |
| Pinned sets, 720 rows (BINOMDIST has none) | 0 |
| One, two or four rows per occupied cell (2,965, 4,104 and 5,300 rows) | 0 |
| Eight rows per occupied cell (6,745 rows) | 2 |
| Random sets of those four sizes, expected | 0.8, 1.3, 1.4, 1.7 |
| The plan's batches as first planned (plan section 9.4) | 8 |
| With one aimed batch per missed fix (plan section 9.4) | 12 |

Ten of twelve real fixes changed no row of an 84,131-row bank. The one row that saw the other two
(`BINOMDIST(14885, 45000, 0x3fd58896360aa93c, TRUE)`) is a row an earlier fix lane had banked from
its own Excel questions, which is the kind this design protects first. No choice of explicit rows
protects last-bit behaviour: seeing a one-row change is a lottery whose odds are the sampling
fraction. That is the batches' job, and the canary layer must never be quoted for it.

**Twelve deliberate changes.** Twelve one-line mutants of `binom_dist_kernel` and
`binom_cumulative`, each built in a scratch copy: truncation of `k` dropped, `k = n` refused, the
trial limit dropped, the two `p = 0` and `p = 1` special results changed, mass and cumulative
swapped, `p = 1` refused, `k` in (-1, 0) accepted, and four numeric regime changes. A set sees a
mutant when one of its rows changes its answer; no Excel answer is needed for that.

| Row set | Rows | Mutants seen, of 12 |
|---|---:|---:|
| Full bank of BINOM.DIST | 71,359 | 2 |
| Pinned | 120 | 2 |
| One row per occupied cell | 155 | 2 |
| Four rows per occupied cell | 542 | 2 |
| One row per occupied cell, plus 120 rows for declared cells the bank does not hold (non-integer and negative `k`, `k` at and above `n`, the trial limit, `p` at 0 and 1 and beyond) | 275 | 8 |
| The same with two and with four rows per occupied cell | 411 and 662 | 8 and 8 |

155 rows see what 71,359 see. 120 more rows, in cells the bank never visited, see six further
mutants, and more rows per cell add nothing. The four still unseen are the last-bit kind (the
stored complement replaced by `1 - p`, the `k = n - 1` shortcut moved or removed, the cumulative
at `k = 0` taken through the incomplete beta): they change none of these rows and are left to the
batches. Batches were not run against the mutants here; the plan measured the first of the four
in the other direction, as the dc-j9k.76 fix, which changes 116 rows of `small-p-decimal`. So the
selection rule is range first, and the declared cell list matters more than the number of rows.

### 3.5 How big, and why

Size = protected history + rows to hold every declared pair + quota x numeric cells, capped by a
replay budget of 50 ms a row unoptimised in wasm (the limit `witness pin` already applies). The
ranges below are estimates from that formula and the counts of section 4.2; the one measured part
is BINOM.DIST's numeric file at the end of this section.

| Function | What sets the size | Canaries |
|---|---|---:|
| ISEVEN | One argument: 58 numeric cells held by the bank at quota 2, twelve typed kinds, the parity and truncation edges around integers and 2^53, two historical structural failures | 150 to 200 |
| SIN | 44 cells at quota 4, typed kinds, its 12 former misses, the rows that depend on the CPU | 200 to 300 |
| BINOM.DIST | 155 numeric cells at quota 4 (542 rows measured), 120 declared edge rows, typed pairs as BINOMDIST's bank already has them (739 rows hold every pair its 3,275 rows hold), seven clusters at 256 rows at most, the 13 CPU rows | 1,000 to 2,000 |
| TEXT | Format-code classes crossed with value classes and locale facts | several thousand |

Aliases that Excel answers identically (BINOMDIST and BINOM.DIST gave equal digests on 4,294,290
invocations) share one file that names both.

A prototype of the numeric part for BINOM.DIST, built by these rules from the bank and the 120
declared-edge rows (no typed rows, no history; the edge rows carry our own answers until Excel is
asked): 79 rows hold all 590 pairs; with quota 4 the file is 662 rows in 261 cells with 219.3
effective cells, against the bank's 71,359 rows in 155 cells with 22.7. It is 217,466 bytes as
one JSON row per line.

## 4. The diversity measure

### 4.1 Definition

For any set of rows of one function, under classifier version `v`:

- **rows**: the depth.
- **signatures**: distinct (arity, kind of each argument).
- **cells held / declared**: distinct cells the rows occupy, against the function's declared
  cell list. Until a function has a list, the page shows cells held alone, and says so.
- **effective cells**: `exp(-sum p_c ln p_c)` over the share `p_c` of rows in each cell (the Hill
  number of order 1): the number of equally filled cells that would be as spread as this set.
- **pairs held / declared**, in the detail view: the selection criterion of section 3.3.

A reader can trust it for four reasons. It is recomputed from the fixture file by a published
classifier, with no engine. Adding rows to cells already held raises neither cells nor
signatures, and piling rows into a few cells lowers effective cells, so depth cannot pass for
range. The denominator is reviewed
text. And every number carries the classifier version.

What it is not: the cells are our partition of the inputs, not Excel's; a held cell means a few
rows there agree, not that the cell is right throughout; and it says nothing about the last bit.

### 4.2 Measured on the bank

Classifier v0 (argument and result strata of section 3.1, no function axes), on the full bank as
`cargo xtask witness judge --bank full --trace` decodes it at evidence revision `4ef2c244`, and
on the pinned sets. "Rows that hold the same pairs" is a greedy cover.

| Function | Set | Rows | Signatures | Cells | Effective cells | Pairs held | Rows that hold the same pairs | Results |
|---|---|---:|---:|---:|---:|---:|---:|---|
| BINOM.DIST | full bank | 71,359 | 2 | 38 | 8.6 | 84 | 20 | all numbers |
| | pinned | 120 | 1 | 11 | 8.4 | 38 of 84 | 10 | all numbers |
| ISEVEN | full bank | 57,066 | 1 | 58 | 21.7 | 58 | 58 | all logical |
| | pinned | 120 | 1 | 27 | 20.3 | 27 of 58 | 27 | |
| SIN | full bank | 2,141 | 1 | 44 | 14.9 | 44 | 44 | 1,925 numbers, 216 `#NUM!` |
| | pinned | 120 | 1 | 18 | 14.2 | 18 of 44 | 18 | |
| BINOMDIST | full bank | 3,275 | 17 | 1,591 | 750.8 | 2,301 | 739 | 717 numbers, 2,316 `#NUM!`, 185 `#VALUE!`, 57 other errors of five kinds |
| NEGBINOM.DIST | full bank | 3,864 | 17 | 1,662 | 719.0 | 2,354 | 758 | 1,245 numbers, 2,384 `#NUM!`, 178 `#VALUE!`, 57 other errors |
| | pinned | 120 | 1 | 66 | 49.3 | 143 of 2,354 | 34 | |
| BINOM.INV | full bank | 2,308 | 1 | 212 | 20.1 | 165 | 68 | 1,675 numbers, 633 `#NUM!` |
| | pinned | 120 | 1 | 50 | 13.5 | 107 of 165 | 41 | |
| CRITBINOM | full bank | 1,420 | 1 | 60 | 3.1 | 77 | 24 | 1,372 numbers, 48 `#NUM!` |
| | pinned | 120 | 1 | 12 | 1.9 | 45 of 77 | 12 | |
| BINOM.DIST.RANGE | full bank | 1,224 | 1 | 28 | 4.4 | 61 | 22 | 614 numbers, 610 `#NUM!` |
| | pinned | 120 | 1 | 11 | 4.9 | 34 of 61 | 10 | |
| NEGBINOMDIST | full bank | 1,804 | 1 | 18 | 7.4 | 32 | 8 | all numbers |
| | pinned | 120 | 1 | 14 | 7.7 | 29 of 32 | 7 | |

With the function axes of section 3.1 BINOM.DIST's bank holds 155 cells (22.7 effective) and 301
pairs, which 37 rows hold; its pinned set holds 26 cells and 145 of the 301 pairs.

What the numbers say:

- **BINOM.DIST's 71,359 rows hold 38 cells.** There is no error result among them and no text,
  blank or error argument. BINOMDIST, the same function under its old name, holds 1,591 cells in
  3,275 rows because one typed sweep visited it. Depth and range are different quantities, and
  only one of them was on the dashboard.
- **ISEVEN's 57,066 rows are one signature.** Not one row passes a logical, text, blank or error.
- **The pinned 120 hold 41% to 65% of their bank's pairs** for six of the eight functions that
  have pins, 6% for NEGBINOM.DIST and 91% for NEGBINOMDIST. BINOMDIST has no pinned set. An
  ordered canary prefix would hold more with the same 120 rows: 20 rows hold every pair of
  BINOM.DIST's bank, where its 120 pins hold 38 of 84.

## 5. How rows leave routine replay

This refines plan section 8.2 and the tiers proposal (dc-jkf7s). Nothing is deleted from
CalcFunc-Evidence under any of it.

**Three sets per function.** The *canary file* is curated and bounded. The *active replay set* is
the canary file plus every protected identity (all former mismatches, also those of wholesale
defects; conflicts; unread and refused obligations): machine-held, replayed when a lane touches
the function and nightly. The *archive* is every other ordinary row: replayed monthly, before a
release, and after a relevant kernel, coercion, transport, CPU-path or Excel-build change.

**A function's ordinary rows may move to the archive when all of these hold, and are recorded:**

1. Its portfolio is in place (section 9.1): the cell list is declared, the canaries hold every
   declared pair and quota or list the holes, and the batches are captured and verify on the
   reference class with zero open clusters.
2. **Range is preserved:** every cell and pair the leaving rows hold is held by the canaries.
   This is a count, checked by the tool that writes the move.
3. **Nothing the bank saw goes unseen.** The function's kernel history is replayed as in section
   3.4 (22 builds took about three minutes here): for every past commit that changed a bank row,
   the canaries or the batches see it too. A leaving row that was the only one to see a fix
   becomes a canary, tagged sole witness. For the binomial family that is the one BINOMDIST row
   of section 3.4.
4. The tiers' dwell: two exact full replays at least 30 days apart with no loss between them.
5. The plan's detection criterion, written before it is measured, and restoration demonstrated
   from the evidence revision.
6. The owner adopts the move for that function. The move is a manifest change that lists the
   rows by identity, with before and after counts of rows, cells, pairs, replay seconds and bytes.

A new failure in any tier promotes the row for good and returns the function to full replay
while it is investigated. Functions with unresolved historical identities stay full, as the tiers
proposal says.

What the measurements predict: on BINOM.DIST's evidence the full bank's replay adds no sight over
155 well-chosen rows for gross changes and one row in 84,131 for last-bit ones. The cost of
keeping it in routine replay is small (9.78 s for BINOM.DIST in the tiers' timing); the cost of
relying on it was that ten fixes passed it unseen.

## 6. The dashboard

The change is to the existing Function Bank page (`docs/fun/function-bank.html`, built by
`docs/fun/tools/refresh_function_bank.py`), not a new page. Today a function's panel shows Excel
answers, matched, missed, worst miss, then "Fuzz coverage". It gains one block between them:

```
Test portfolio                                                     in place · 1 open cluster
  Canaries      1,412 rows · 17 signatures · 498 of 520 cells · 301 effective      all match
                former mismatches 406 · cluster representatives 7 · holes 22 (list)
  Full bank     71,359 rows · 2 signatures · 38 cells · 8.6 effective              all match
  Batches       6 batches · 11.8 M invocations · 11.6 M distinct · 307 discrepancies in 3 open clusters
                small-exhaustive   4,294,290   exhaustive: every n <= 64, every k <= n, ...      9
                uniform-control    1,000,000   sampled: n uniform 1..3,999, ...                  0
  Classes       AMD (Excel's Ryzen)   reference   canaries 1,412 of 1,412 · batches 82 of 82 chunks
                Intel (Haswell)       12 rows await an Intel Excel reading (dc-ymjf.7)
                Software x87          6 rows differ from the reference (dc-d24r4)
```

(The canary and batch figures in this sketch are placeholders. The full-bank line is today's. The
class lines are the 13 rows of plan appendix B, which are known and not yet banked.)

- The table of all functions gains two sortable columns: **cells** (held of declared) and
  **batch invocations**. A function with 57,066 rows and one signature then looks like what it is.
- The claim line travels with every batch count, and discrepancies stay a count beside the total,
  as plan section 6.2 rules.
- The class lines use the words of section 7: "await an Intel Excel reading" and "differ from the
  reference", each with its owning bead. No red for a row that awaits.

**Data.** No new status file. `witness-status.tsv` gains a third `bank` value, `canary`, and four
columns on every row: `signatures`, `cells`, `cells_declared`, `effective_cells` (written by the
judge, which already decodes every row). `batch-status.tsv` is the plan's (GB.8); the page reads
its claim, invocations, distinct invocations, discrepancies and open clusters. Both files gain a
`class` column, and a row for a non-reference class carries `equal_reference`, `awaiting` and
`differs`. The refresh script adds one constant, `PORTFOLIO`, beside `BANK` and `FUZZ`, and the
panel code adds the block. `/status` gets three totals: functions with a portfolio in place,
canary rows, and rows awaiting an Intel reading.

## 7. Platform classes

**One implementation.** The calculation code never asks which processor it runs on. That holds
today: `crates/calc-func/src`, `crates/calc-value/src` and `crates/calc-engine/src` contain no
CPUID read and no feature detection; the only one is in the test support file
`tests/f1_support/x87_cpu.rs`, which decides whether a test compares. It becomes a mechanical
rule in `tools/xtask/architecture.json`. The numeric backend is chosen at compile time (hard x87
on x86-64, software x87 elsewhere), never by vendor.

**Evidence is per class.** A class is keyed as plan section 5.3 keys it: numeric backend, CPU
family and model, OS C runtime. Three are named on the page:

| Class | What it is | What a difference from the AMD reading means |
|---|---|---|
| AMD reference | Hard x87 on the Ryzen that runs Excel (Family 23 Model 96). The EPYC host is credited to it only where GB.W has shown the two agree | A discrepancy: a cluster, a bead, a fix |
| Intel | Hard x87 on an Intel CPU (Haswell, Family 6 Model 60, today) | Not known. Excel on Intel runs the same instructions we run, so the likely reading is our Intel answer. The row **awaits an Intel Excel reading** |
| Software x87 | The browser, ARM, and `--features soft-x87` | A difference of that build from Excel's reference machine, with a known cause (the transcendental instructions rounded exactly). It is shown as "differs from the reference" and owned by dc-d24r4 and dc-as2q1 |

For last-bit purposes the function on each class is its own subject of evidence, as the owner put
it: SIN on AMD and SIN on Intel have separate counts, and one code path.

**A row's states in a non-reference class:**

- *equal to the reference*: our answer on this class equals Excel's AMD reading. Credited as
  agreeing with the reference on this input; it says nothing about Excel on this class.
- *awaiting* (Intel): our answer differs from the AMD reading and no Excel reading exists for
  this class. It is neither a pass, since no Excel on this class has said so (provenance before
  value), nor a failure, since no Excel answer contradicts it.
- *matched* or *mismatched on this class*: once an Excel of this class has been read. The reading
  carries its CPU, and a mismatch is then a discrepancy of that class like any other.
- *differs from the reference* (software x87): there will be no Excel that runs this class, so
  its target is the reference.

**How this sits with the headline rule.** The corpus headline is unchanged: a formula cell
matches the recorded Excel value or it fails, and a refusal fails, over all formula cells. A
corpus run names its class in its header, and reference counts come from the reference class.
The bank, canary and batch counts on the page are the reference class's. The other classes are
shown under them and are never folded into them, in either direction: awaiting rows do not lower
the function's reference count and are not counted as matched anywhere.

**Noting and queueing.** A row whose answer differs between classes is tagged class-sensitive in
the canary file, with our answer on each class beside the reference reading. For Intel, the rows
of each function go into one input file for `cargo xtask witness read --inputs`, which freezes our
Intel answer as the prediction; an Intel Windows machine with Excel runs it under dc-ymjf.7. One
bead per function family, not one per row. The first entries are the 12 rows of plan appendix B.

**What the tag buys the next implementation.** A Python or C# port that uses its platform's
`log` will differ on exactly the kind of row the tag marks. The fixture tells it so before it
goes looking for a defect.

**Why the rows move.** The probe made for dc-as2q1 traced the 13 appendix-B rows call by call
(78 transcendental calls: 61 `FYL2X`, 17 `F2XM1`). On the eight rows where hard x87 on Intel and
the software x87 give different BINOM.DIST answers, the first differing call is always an `FYL2X`
with `y = ln 2` on which Intel returns one unit of the 64-bit significand less than the exactly
rounded value. On seven of the eight the two results lie on either side of a binary64 rounding
midpoint, so the stored logarithm differs by one double and the kernel carries that to hundreds
of units. On the eighth (row 808457) the one-unit differences stay in extended precision and
arrive as 1 ulp. On three of the five rows where both differ from Excel, Intel and the exact
rounding agree on every call, so AMD's instruction must return something else there. Whether a
bit-exact model of each vendor's instruction is tractable is the subject of that bead.

## 8. Formats for the long term

**The fixture kit** is what another implementation takes away:

| Part | Format | Read by |
|---|---|---|
| Canaries, one file per function | `dnacalc-witness-set/1` with profile `canary/1` (below) | Any JSON reader |
| Batches | `dnacalc-gen/1` recipes; `dnacalc-batch-manifest/1` digests and listed rows | The reference generator in Python (standard library only, `tools/calc-verdict/tests/fixtures/generator/`), or a port checked against its golden vectors |
| Index | `MANIFEST.tsv`: path, SHA-256, rows, classifier version, Excel keys | Anything |
| Specification | One document for the value tokens, the canary profile and the classifier, with a JSON Schema and a reference reader and classifier in plain Python | A person |

**Value tokens** are the WitnessSet's and stay: a number is `"0x"` and the 16 hex digits of its
binary64 bits; a logical is a JSON boolean; a blank is `null`; an error is `{"error": name}` with
the fourteen names mapped to Excel's display texts in the specification; text is a JSON string
whose `\uXXXX` escapes are UTF-16 code units, lone surrogates included; an array is nested rows.
Omitted arguments and literal forms need a token each; that is a format change and is specified
with the profile.

**The canary profile** adds, to a WitnessSet:

- at the top: `profile`, `classifier` (version, and the function's cell-list revision),
  `coverage` (rows, signatures, cells, cells declared, effective cells, pairs, the holes),
  `aliases`, `selection` (seed, tool revision, evidence revision);
- on a reading: the Excel file version, the CPU brand string, vendor, family and model, the OS,
  bitness, the capture date, and the Excel key of plan section 5.1;
- on a row: a stable `id` (a hash of function, typed arguments and invocation facts, so identity
  survives reordering), `cell`, `why` (a closed vocabulary: `pair`, `cell`, `edge:<name>`,
  `former-mismatch:<bead>`, `cluster:<bead>`, `diamond:<locator>`, `lesson:<name>`,
  `note:<Handbook id>`, `usage`, `conflict`, `sole-witness:<commit>`, `class-sensitive`),
  `formula` (the worksheet formula with its cell bindings, for an implementation that has only a
  formula evaluator, and the only honest form for literal and omitted arguments), and for
  class-sensitive rows `classes` (per class: our answer, Excel's reading on that class or null,
  the state).

One row per line, in canary order, so a diff reads as rows added and removed with their reasons.

**Versions.** Each file names its format and profile versions. The kit is released as a dated
snapshot (a tag and the manifest). A reading is never edited: a new Excel build adds readings,
and a disagreement becomes a `conflict` row with both.

**Curation.**

- *Who adds.* The selector proposes; a lane reviews the diff and commits it with the bead. The
  batch path adds cluster representatives through the existing harvest. A Handbook note adds its
  example.
- *Who prunes.* Nobody prunes a protected row: the protected identities are an append-only ledger
  beside the files, and a keeper check fails if one is missing from the active set. An
  unprotected cell filler may be replaced only by the selector, when the classifier or the cell
  list changes, with before and after coverage in the commit.
- *How a change is reviewed.* As a text diff, with three mechanical checks: the header's coverage
  recomputes from the rows; every row has a reading with a known Excel key; no protected identity
  is gone.
- *When Excel changes.* Canaries are few enough to re-read whole on a new build. Batches follow
  plan section 5.5.
- *The Handbook.* A numbered note cites the canary ids that show it, and a canary cites the note
  in its `why`. A function's Handbook page shows the same portfolio block as the Function Bank,
  from the same data. The narrative says why Excel does it; the fixture is the proof that it does.

**Where the files live.** `crates/calc-func/tests/canaries/<FUNCTION>.json` in this repository,
next to the pinned sets, which become the generated prefix. At about 170 bytes a row (the pinned
files today), 500 functions at 1,000 rows are about 85 MB of text; if that proves too much for the
main repository the kit moves to its own, published with the Handbook. That is question 2 of
section 10.

## 9. The sweep

### 9.1 When a function's portfolio is in place

| | Condition | Shown by |
|---|---|---|
| P1 | The cell list is declared and reviewed | The file, with unreachable cells and reasons |
| P2 | The canary file is committed: every declared pair held, every numeric cell at quota, every protected identity present, the holes listed with reasons; every row has an Excel reading at a known key | The coverage header, recomputed |
| P3 | The canaries are judged on each class: reference rows match or belong to an open cluster; Intel and software lines exist; class-sensitive rows are tagged and the Intel input file is written | `witness-status.tsv` rows by class |
| P4 | Batches: an exhaustive typed grid or the reason none applies; a sampled control; an edge walk at every declared numeric boundary; every applicable lesson. All captured at the reference key and verified offline; discrepancies re-asked, banked and clustered | `batch-status.tsv` |
| P5 | Sensitivity measured on the function's own history where it has one: the fixes its canaries see, the fixes its batches see, the misses listed | A table as in section 3.4 |
| P6 | The dashboard block and the Handbook links are generated from committed data | The page |
| P7 | The replay decision is recorded: full replay stays, or the archive move of section 5 | The manifest |

States on the page: none, canaries only, batches only, in place, in place with open clusters.

### 9.2 The binomial family today

| | BINOM.DIST | BINOMDIST | BINOM.INV | CRITBINOM | BINOM.DIST.RANGE | NEGBINOM.DIST | NEGBINOMDIST |
|---|---|---|---|---|---|---|---|
| Bank rows, all matching today on this host | 71,359 | 3,275 | 2,308 | 1,420 | 1,224 | 3,864 | 1,804 |
| Signatures / cells (v0) | 2 / 38 | 17 / 1,591 | 1 / 212 | 1 / 60 | 1 / 28 | 17 / 1,662 | 1 / 18 |
| Typed or error arguments in the bank | none | yes | none | none | none | yes | none |
| Error results in the bank | none | 2,558 | 633 | 48 | 610 | 2,619 | none |
| Pinned rows | 120 | none | 120 | 120 | 120 | 120 | 120 |
| P1 cell list | prototype here | no | no | no | no | no | no |
| P2 canary file | no | no | no | no | no | no | no |
| P3 classes | 13 rows known, not banked | no | no | no | no | no | no |
| P4 batches: call lines in the reviewed recipes | 8 | 7 | 6 | 6 | 7 | 4 | 1 |
| P4 captured manifests in the repository | none | none | none | none | none | none | none |
| P5 sensitivity | section 3.4 and plan 9.4, for the family as a whole | | | | | | |

None of the seven is in place. The recipes exist and are reviewed, the detection measurements
exist, and the bank supplies candidates for every numeric cell it holds. What is missing is the
cell lists, the typed and edge cells for five of the seven (readings to request), the canary
files, the class lines, and the captured manifests that GB.3a brings.

### 9.3 Order

The catalogue's priority order (`docs/fuzz/order.tsv`: usage score x complexity score), taken by
family (`kernel_file`), because a cell list, a lesson and a recipe serve all the siblings.
Canaries go first for every family: they need only the WitnessSet and the reading path, both of
which exist, while batches for TEXT, SUM, VALUE, VLOOKUP and the other high-usage functions wait
for the language extensions of plan section 12. The sweep is low priority and never displaces a
fix lane; one family is one lane's work.

### 9.4 Milestones

Each is sized for one Codex lane. PF.1 to PF.4 are the tooling, PF.5 on are the sweep.

- **PF.1 · Classifier and diversity in the judge.** Linux, no Excel. Port the prototype classifier
  to calc-verdict (portable, tested natively and in the browsers) with its specification and the
  Python reference; `witness judge` writes signatures, cells and effective cells. Reproduce the
  table of section 4.2 from evidence revision `4ef2c244`.
- **PF.2 · The canary profile and the selector.** Linux; Touchstone at bulk priority for reading
  requests. The profile, its schema and reference reader; `cargo xtask fuzz canary select --func
  F` from a declared cell list, the bank, the sweep records and the ledgers; reading requests with
  frozen predictions for empty cells; the three review checks. Deliver the seven binomial files;
  repeat section 3.4's two measurements on them and report the counts.
- **PF.3 · Platform classes in the status files.** Intel Linux, AMD Linux and wasm; no Excel. The
  class key in judge and batch reports; the states of section 7; the Intel input files; the
  no-processor-check rule in `architecture.json`. The 13 appendix-B rows appear as reference
  matches, 12 awaiting on Intel and 6 differing on software x87, each with its bead.
- **PF.4 · The Function Bank block.** After GB.8 and PF.1 to PF.3. Linux. The data and the page as
  section 6 describes; the two totals reconcile with the status files; the binomial family shows
  all three parts.
- **PF.5 · The pinned prefix.** Linux. `witness pin` takes the canary order where a canary file
  exists; pairs held by the 120 pins before and after, per function; no protected pin is lost.
- **PF.6 · The first archive move: ISEVEN.** After PF.2. The six conditions of section 5 on the
  tiers proposal's trial function, with ERF.PRECISE as the dense control; the owner adopts or not.
- **PF.7 · The kit, used without our Rust.** A dated snapshot, the implementer's guide, and a
  plain-Python runner that judges a user-supplied function against a canary file and a batch
  chunk. Shown on two functions implemented in Python for the purpose.
- **PF.8 onward · One family per lane,** in the order of 9.3: declare the cells, select, request
  readings, write the recipes with the lessons that apply, hand the recipes to the capture
  runner, record P1 to P7. The first three: the top of `order.tsv` by family, canaries only
  (TEXT and the format family; SUM and the aggregates; VALUE and text-to-number).

Windows or Excel is needed for: the reading requests (Touchstone, from Linux), batch capture (the
scheduled runner), and Intel Excel readings (an Intel Windows machine, dc-ymjf.7).

## 10. Open questions for a reviewer

1. **"Every former mismatch", literally?** Section 3.3 keeps all of them in the active replay
   set but bounds the curated canary file at 256 rows a cluster for wholesale defects. The bead
   says every former mismatch; the tiers proposal protects them all in Active. Is the bounded
   file acceptable?
2. **Where the canary files live:** this repository (reviewable beside the code, about 85 MB at
   full sweep) or a fixtures repository published with the Handbook.
3. **Quotas.** 1, 2, 4 and 8 are a first setting. The measurements say range matters and depth
   within a cell does not, for gross changes. Should numeric cells drop to 2 and the saving go to
   more declared edges?
4. **Software x87 wording.** "Differs from the reference" treats the browser's rows as known
   differences with an owner. Should the browser product's own status line count them as
   mismatches outright? Section 7 keeps them out of the reference count, and shows them.
5. **The function axes are hand-declared.** They are the part that carried the mutation result.
   Who reviews a cell list, and does the Handbook's "domain and edges" section become its source?
6. **Error names.** The WitnessSet writes `{"error": "Num"}`, a Rust variant name. Keep it with a
   mapping table, or move to Excel's display text in a `/2` format?
7. **Random against chosen.** At one row per cell the chosen sets saw 0 of the 2 fixes that
   random sets of the same size had an expected 0.8 of. Both are lotteries, but should a small
   random remainder (say 10% of the file, seeded) be kept as a control?

## Appendix. Reproducing the measurements

All on dna-koderbot (Intel Haswell under KVM), 2026-12-06, engine `8e12d4160` unless a commit is
named. Scratch material is in `~/codex-runs/fsp1/` and is not part of the repository.

| What | Command | Result |
|---|---|---|
| Bank rows as judged | `cargo xtask witness judge --bank full --func <F> --report <json> --trace <jsonl>` for BINOM.DIST, ISEVEN, SIN and the six other binomial functions | 71,359 of 71,359; 57,066 of 57,066; 2,141 of 2,141; BINOMDIST 3,275; BINOM.INV 2,308; CRITBINOM 1,420; BINOM.DIST.RANGE 1,224; NEGBINOM.DIST 3,864; NEGBINOMDIST 1,804; all matching |
| Diversity | `python3 div/diversity.py <F> full-bank=<trace> pinned=<pinned file>`, and `--function-axes` for BINOM.DIST | Section 4.2 |
| Twelve fixes | `hist/run_hist.sh`: `git archive <rev>` of the three calculation crates before and after each fix, one probe source, one target folder (the archive must be unpacked with fresh file times, or cargo reuses the previous build); `python3 hist/canary_power.py` | 22 distinct builds, 84,131 distinct rows each; section 3.4. As a check on the route, the builds of 2026-11-25 and 2026-12-05 differ on 552 rows (BINOM.DIST 317, BINOMDIST 130, NEGBINOM.DIST 102, NEGBINOMDIST 2, BINOM.DIST.RANGE 1), through commits outside the twelve |
| Twelve mutants | `python3 hist/mutants.py`, then `python3 div/canary_proto.py <quota>` over its saved outputs | Section 3.4; M2 changes 4,838 bank rows and M6 58,453; the other ten change no bank row. Six of those ten change 1 to 8 of the 120 declared-edge rows |
| Prototype canary file | `python3 div/canary_proto.py 4` | 662 rows, 261 cells, 590 pairs, 219.3 effective cells; `div/BINOM.DIST.canary-prototype.json` |
| Processor checks in product code | `grep -rn "cpuid\|is_x86_feature_detected\|target_feature" crates/calc-func/src crates/calc-value/src crates/calc-engine/src` | No line |
