# The per-function test portfolio

**Design for dc-fxtnv.** Written 2026-12-06 by lane fsp1 on owner direction of the same day, and
revised the same day by lane fsp2 against xr1's read-only review (section 10 lists each finding
and what changed). It builds on [the smart-fuzzer plan](../research/smart-fuzzer-plan.md) (the
recipe language, digests, diamonds, the Excel key) and refines [the witness bank
tiers](witness-bank-tiers.md) (what leaves routine replay). Sections 3.4, 4.2 and 9.2 are fsp1's
measurements; sections 3.5, 5 and 6 add fsp2's. Their commands are in the appendix. Everything
else is a proposal until it is built. Excel was not asked for this document.

The owner's frame: each function gets an explicit corpus of individually held cases, chosen by the
smart fuzzer, which are "the canaries in the coal mine for any implementation change", and recipe
batches which "protect the last-bit claims". The dashboard shows depth and range for both. The
function library, its evidence and the Handbook are to last decades and serve the next ten
implementations in other languages, so the fixtures must be readable without our Rust, and lean.

## 1. Decisions

1. **Two layers, two jobs.** The canary corpus holds every kind of behaviour by a named case. The
   recipe batches hold last-bit agreement over stated sets of invocations. Neither is asked to do
   the other's job, and their counts are never added (plan section 6.1).
2. **Canaries are chosen by range, not by sampling.** The selector holds every pair of argument
   kinds, and every declared regime cell of the function by a small quota; adds the protected
   history and a small seeded random control; and asks Excel for what nothing holds. A function's
   regimes are declared as data, never as code.
3. **The size follows from the function.** Estimates: about 150 cases for ISEVEN, 200 for SIN,
   1,000 to 2,000 for BINOM.DIST, several thousand for TEXT. Not a fixed 1,000. A row is about
   223 bytes in the revised format (measured).
4. **Range is the diversity measure:** the typed range (every kind and error kind at every
   argument, every pair of kinds across two arguments) held of declared, and regime cells held of
   declared, shown beside rows and signatures. It is computed from the fixture file alone by a
   versioned classifier.
5. **Rows leave routine replay only through the portfolio, and only where it pays:** for the 41
   functions whose full bank is over 20,000 rows (two thirds of the bank's rows). The canaries
   must hold every pair and cell the leaving rows hold, the batches must verify, and a replay over
   the function's own history must show nothing the full bank saw going unseen.
6. **One implementation, evidence per platform class.** The code never asks which processor it
   runs on, and a mechanical check says so. A class is the x87 backend the build chose and, for
   the hardware backend, the processor class of the x87 atlas. Classes exist only for functions
   that reach the four vendor-dependent instructions (dc-xado4's tag). An Intel row that differs
   from the AMD reading is "awaiting an Intel Excel reading", kept in its own status file, never in
   the reference counts.
7. **Fixtures are language-neutral and versioned:** `dnacalc-witness-set/2`, one JSON object per
   line, with values in the typed form the verdict path already uses and no engine fields; the
   `dnacalc-gen/1` recipes and their manifests; one specification with a JSON Schema and a
   reference reader, classifier and runner in plain Python. They are authored here and published
   as the Handbook's versioned test suites.
8. **The sweep goes by family in the catalogue's priority order,** canaries first. Families
   whose Excel answers depend on locale wait for GB.W; the aggregates go first.

## 2. The two layers

| | Canary corpus | Recipe batches |
|---|---|---|
| What it is | Explicit cases, each held individually with its arguments, Excel's answer and the reason it is there | Generators (`dnacalc-gen/1`) that enumerate or sample millions of invocations, with digests of Excel's answers |
| Protects | Behaviour by kind: every argument kind and signature, every error and result class, every domain edge and regime, every past mismatch | Last-bit agreement over a stated finite set or distribution |
| Who notices what | Any implementation change that moves a behaviour fails a named case, on every platform, in seconds | A change that moves one answer in a million fails a chunk digest, and `batch diff` lists the rows |
| Never claims | Last-bit correctness of a region; a share of the input space; that a held cell is right everywhere inside | Anything outside its axes; typed, literal, array or reference forms it does not enumerate; behaviour inside a workbook |
| Size | 10^2 to 10^3.5 per function | 10^6 to 10^7 per function |
| Stored | The cases themselves, one per line, reviewed as text diffs | Recipes, seeds and digests; Excel's answer only where a platform class differed |
| Runs | Pinned prefix on every commit, natively and in the browsers; the whole file when a lane touches the function, and nightly | Offline verification nightly and after kernel changes; live capture by the scheduled runner |

The layers feed each other. A discrepancy found by a batch becomes a diamond, and its cluster
representative and neighbourhood rows become canaries (plan section 7). A canary cell with
numeric risk gets a batch that sweeps it. A lesson learnt from a fix is instantiated as a batch
for every sibling and as one canary per sibling.

Section 3.4 measures why both are needed: explicit rows, however many, hardly see last-bit fixes,
and batches of numbers say nothing about a text argument.

## 3. How canaries are selected

### 3.1 What the classifier reads from a row

The classifier (version 1) reads two things from every row.

**Its kinds**, for the typed pairs. Each argument is one of: number, logical, text (empty,
numeric, other), blank, missing, error, array (1x1, row, column, 2-D). Where the function coerces
a value differently by where it stands, the kind also carries its **form**: in a cell or range, or
a literal in the formula (`SUM("1")` is 1, a cell holding the text "1" is skipped). Errors pair as
one kind; each of the fourteen error kinds is held once per argument position on its own. The
result is a number, logical, text, one of the fourteen errors, or an array. A **signature** is
the arity and the kind of each argument.

**Its regime cell**, for rows whose arguments are all of the kinds the function computes on
(numbers, and logicals where it takes a flag). Every numeric argument and numeric result has a
universal stratum: +0, -0, or one of eight bands on either sign (subnormal; normal below 1;
exactly 1; integer below 2^31; non-integer from 1 up; integer from 2^31 below 2^53; from 2^53
below 2^1000; from 2^1000), 18 strata where version 0 had 192 combinations. A function's
**declared axes** say which regimes matter for it: for BINOM.DIST, `k` against `n` (below 0, 0,
`n - 1`, `n`, above `n`, near the mode, either side of it), the region of `p` (0, below 2^-12,
below 0.5, 0.5, below 1, within 2^-12 of 1, 1, outside), the band of `n` (to 64, to 4,096, to
2^31, beyond) and the flag. The regime cell is the tuple of the declared axes. Its list is finite
and reviewed, and a cell that cannot be reached is listed with its reason (Value2 cannot carry a
subnormal or -0, so those stay with the protected sheet-case probes).

**Route** (the kernel's route mask and iteration band where the kernel carries trace markers:
RATE, IRR and YIELD today) and **history** (former mismatch, cluster representative, conflicting
reading, lesson instance, Handbook example, a usage signature from real workbooks, sole witness of
a past fix) are reasons for choosing a row. They are written in its `why` and are never part of a
cell, so another implementation is never asked to reproduce our routes.

Three rules keep this lean and honest:

- **Kinds and strata are computed from the row alone,** by a small versioned classifier with a
  specification and a Python reference, so any implementation can recompute them.
- **The declared axes are data,** one file per function beside its canary file
  (`<FUNCTION>.axes.json`): each axis is a list of named strata, each with a condition over the
  arguments in a small expression language (the argument values, + - * /, floor, comparisons,
  named constants). The classifier evaluates them; no per-function Rust or Python is written. The
  language is specified in PF.1.
- **The axes are reviewed as text** in the commit that adds them, and the Handbook shows them as
  the function's domain and edges. Where the kernel branches, a few one-line mutants as in
  section 3.4 check that the declared cells see them (P5 of section 9.1).

### 3.2 Where candidates come from

The full bank; the steered fuzzer's sweep records; batch discrepancies with their neighbourhood
probes; cluster representatives (`tests/witnesses/fuzz_representatives/`); the worked examples of
Handbook notes; the argument signatures that real workbooks use for the function (the corpus
formula shapes); the labelled inputs of the Handbook's battery (`data/battery/FUNC.<F>.json`,
541 files of typed probes such as `ISEVEN("")` and `ISEVEN(#N/A)`, with OxFunc's own answers
and no Excel: their inputs are candidates, their answers are not readings); and, for a declared
cell or pair with no candidate, **a reading request**: the selector has the steered fuzzer's
region generators aim at the cell, freezes our prediction, and the inputs go through the
existing reading path (`cargo xtask witness read --inputs`, or Touchstone at bulk priority). The
fuzzer does not only find discrepancies, it fills the map.

### 3.3 The selection

1. **Protected rows:** every row of every small historical cluster (256 rows or fewer), every
   cluster representative, every conflicting reading, every Handbook example, every sole witness
   (section 5). For a wholesale historical defect (BINOM.DIST once had 38,335 failing rows of
   70,349, ERF.PRECISE 367,196 of 613,943), the canary file takes a sample of the cluster
   stratified by cell, 256 rows at most, and the cluster's diamond recipe covers the region as a
   batch. All its rows stay in the active replay set (section 5); only the curated file is
   bounded.
2. **Pairs:** every pair of argument kinds across any two argument positions is held by at least
   one row, and every error kind in every position. Kinds, not numeric bands: text in argument 2
   with an error in argument 3 is one pair, not a product with every numeric stratum.
3. **Regime cells:** every declared cell is held by its quota: 1 where the behaviour is discrete
   (an error result, an exact integer result), 2 otherwise, 4 for a cell that a lesson, an open
   cluster or a past cluster marks.
4. **A random control:** 24 rows of the bank, drawn by keyed hash under the selection seed and
   tagged `random`. Section 3.4 shows that chosen and random rows both see one-row changes only by
   lottery; the control is a cheap net for regimes nobody declared, not a last-bit claim.
5. **Deterministic choice:** inside a cell, the row with the lowest keyed hash of its identity
   (function, typed arguments, forms, reading context) under the selection seed and classifier
   version. Two runs of the selector give the same file.
6. **Order:** greedy by new pairs and cells held, protected rows first among equal gains, and
   every sole witness of a past fix inside the first 120. The first 120 rows are the pinned set
   that every commit runs natively and in the browsers. Today's pins are an evenly spaced sample
   and hold under half of their bank's own pairs (section 4.2).

### 3.4 What explicit rows see: two measurements

Measured by fsp1 with classifier version 0 (section 4.2).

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
selection rule is range first, the declared cell list matters more than the number of rows, and a
quota of 2 loses nothing the measurement can see.

### 3.5 How big, and why

Size = protected history + rows to hold every pair + quota x declared cells + 24 random rows. The
ranges below are estimates from that formula and the counts of section 4.2.

| Function | What sets the size | Canaries |
|---|---|---:|
| ISEVEN | One argument: 58 numeric cells held by the bank at quota 2, the typed kinds and fourteen errors, the parity and truncation edges around integers and 2^53, two historical structural failures | about 150 |
| SIN | 44 cells at quota 2, typed kinds, its 12 former misses, the rows that depend on the CPU | about 200 |
| BINOM.DIST | 155 numeric cells at quota 2, 120 declared edge rows, typed pairs (BINOMDIST's bank needs 739 rows under v0's product; pairs of kinds need far fewer), seven clusters at 256 rows at most, the 13 CPU rows | 1,000 to 2,000 |
| TEXT | Format-code classes crossed with value classes and locale facts | several thousand |

Aliases that Excel answers identically (BINOMDIST and BINOM.DIST gave equal digests on 4,294,290
invocations) share one file that names both.

**Bytes.** fsp1's prototype of BINOM.DIST's numeric part (the bank plus the 120 declared-edge rows
at quota 4; no typed rows, no history; the edge rows carry our own answers until Excel is asked)
is 662 rows: 79 rows hold all 590 pairs, and the file holds 261 cells. In version 1's format
(section 8) the same 662 rows are 147,874 bytes, 223 a row, and 21,475 bytes gzipped (32 a row);
the prototype's format took 328 a row, most of it a stored cell label that the classifier
recomputes. 500 functions at 1,000 rows would be about 112 MB of text and 16 MB compressed; at the
likelier 300 to 500 rows, 34 to 56 MB.

**Time** is a separate budget: a row that takes over 50 ms unoptimised (the limit `witness pin`
already applies) is not pinned; it stays in the whole file, which runs when a lane touches the
function and nightly.

### 3.6 Functions a single call cannot hold

- **Clock:** TODAY, NOW and the functions whose default is today. The reading records
  `calculation_clock`, so their rows are ordinary rows.
- **Random:** RAND, RANDBETWEEN, RANDARRAY. Canaries hold only answers that do not vary: the
  errors, `RANDBETWEEN(n, n)`, the result kind and shape. Neither layer claims a distribution.
- **Workbook context:** CELL, INFO, SHEET, SHEETS, OFFSET, INDIRECT, ROW, COLUMN, ROWS, COLUMNS,
  AREAS, FORMULATEXT, ISFORMULA, ISREF, GETPIVOTDATA, and SUBTOTAL and AGGREGATE over hidden rows
  answer from the workbook. Their canaries are the cells of the one calc-func catalogue oracle
  (`crates/calc-func/tests/fixtures/catalogue`, captured per sheet), counted by the portfolio; the
  witness-set format does not try to describe a workbook. Batches admit scalar-argument functions
  only (plan section 4), so these functions' portfolios are canaries only, and the page says so.

## 4. The diversity measure

### 4.1 Definition

For any set of rows of one function, under classifier version `v`:

- **rows**: the depth.
- **signatures**: distinct (arity, kind of each argument).
- **typed range held / declared**: every kind and every error kind at every argument position,
  and the pairs of section 3.3 step 2. Every argument accepts every kind as input, so the
  declared range follows from the arity alone (`A * 12 + A * 14 + C(A, 2) * 144` for arity `A`
  without forms: 26 for ISEVEN, 968 for BINOM.DIST); a variadic function's axes file names the
  positions that count (for SUM, the first three and the last).
- **regime cells held / declared**: distinct declared cells the rows occupy. Until a function has
  an axes file, the page shows the universal strata of its arguments held of declared
  (`A * 18`), and says that no list is declared.

The exact rules are in [the function test kit specification](../reference/function-test-kit.md);
the reference classifier is `tools/calc-verdict/tests/fixtures/portfolio/classify.py`.

A reader can trust it for four reasons. It is recomputed from the fixture file by a published
classifier, with no engine. Adding rows to pairs and cells already held raises neither number, so
depth cannot pass for range. The denominators are reviewed text, reachable in full. And every
number carries the classifier version.

What it is not: the cells are our partition of the inputs, not Excel's; a held cell means a few
rows there agree, not that the cell is right throughout; and it says nothing about the last bit.

Version 0 also reported **effective cells** (the Hill number of order 1 over the share of rows in
each cell). It is dropped. On the bank it showed concentration (BINOM.DIST: 71,359 rows, 38 cells,
8.6 effective), which rows beside cells held already shows; on a canary file, adding protected
history to one cell lowered it, so a richer file scored worse. Version 0's numbers stay in 4.2 as
measured.

### 4.2 Measured on the bank (version 0)

Measured by fsp1. Classifier v0: the argument and result strata of version 0 (sign x integrality x
magnitude, 192 combinations per numeric argument) and the full product of them as the cell, no
function axes, on the full bank as `cargo xtask witness judge --bank full --trace` decodes it at
evidence revision `4ef2c244`, and on the pinned sets. "Pairs" here are pairs of v0 strata; "rows
that hold the same pairs" is a greedy cover. Version 1's pairs of kinds and declared cells will
give smaller denominators; PF.1 measures them beside these.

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

**Version 1** (PF.1, fsp2), by `classify.py` on the same traces and on the pinned sets at
`877566b88`; BINOM.DIST and BINOMDIST with BINOM.DIST's axes file (576 cells, 66 unreachable with
reasons, 510 declared). Version 1 counts text kinds apart, so BINOMDIST has 25 signatures where
version 0 had 17.

| Function | Set | Rows | Signatures | Typed | Strata | Cells | Result classes |
|---|---|---:|---:|---:|---:|---:|---|
| BINOM.DIST | full bank | 71,359 | 2 | 14 of 968 | 7 of 72 | 61 of 510 | +0, pos/below-1, pos/one |
| | pinned | 120 | 1 | 10 of 968 | 7 of 72 | 14 of 510 | pos/below-1 |
| BINOMDIST | full bank | 3,275 | 25 | 134 of 968 | 47 of 72 | 133 of 510 | 10 classes |
| ISEVEN | full bank | 57,066 | 1 | 1 of 26 | 18 of 18 | | logical |
| | pinned | 120 | 1 | 1 of 26 | 10 of 18 | | logical |
| SIN | full bank | 2,141 | 1 | 1 of 26 | 15 of 18 | | +0, `#NUM!`, four number strata |
| | pinned | 120 | 1 | 1 of 26 | 7 of 18 | | +0, `#NUM!`, two number strata |
| NEGBINOM.DIST | full bank | 3,864 | 25 | 134 of 968 | 47 of 72 | | 10 classes |
| | pinned | 120 | 1 | 10 of 968 | 13 of 72 | | +0, `#NUM!`, two number strata |
| BINOM.INV | full bank | 2,308 | 1 | 6 of 510 | 15 of 54 | | +0, `#NUM!`, two number strata |
| | pinned | 120 | 1 | 6 of 510 | 14 of 54 | | as the bank |
| CRITBINOM | full bank | 1,420 | 1 | 6 of 510 | 11 of 54 | | +0, `#NUM!`, two number strata |
| | pinned | 120 | 1 | 6 of 510 | 10 of 54 | | +0, `#NUM!`, one number stratum |
| BINOM.DIST.RANGE | full bank | 1,224 | 1 | 6 of 510 | 9 of 54 | | +0, `#NUM!`, two number strata |
| | pinned | 120 | 1 | 6 of 510 | 7 of 54 | | +0, `#NUM!`, one number stratum |
| NEGBINOMDIST | full bank | 1,804 | 1 | 6 of 510 | 5 of 54 | | pos/below-1 |
| | pinned | 120 | 1 | 6 of 510 | 5 of 54 | | pos/below-1 |

The typed range is where the banks are thinnest: BINOM.DIST's 71,359 rows hold 14 of 968, and
only the two functions a typed sweep visited hold more than 14. Three-argument functions are
declared at arity 3 here; BINOM.DIST.RANGE's optional fourth argument needs its axes file.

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

**Where it applies.** Only to functions whose full bank is over 20,000 rows: 41 of the 506
functions in `crates/calc-func/witness-status.tsv`, holding 3,200,931 of its 4,794,410 full-bank
rows (ERF.PRECISE 618,437, PMT 291,978, ATAN 181,413, MOD 152,432, INT 124,403, ...). Every other
function keeps its whole bank in routine replay: there the replay is cheap and a move would cost
more review than it saves.

**Three sets per function.** The *canary file* is curated and bounded. The *active replay set* is
the canary file plus every protected identity (all former mismatches, also those of wholesale
defects; conflicts; unread and refused obligations): machine-held, replayed when a lane touches
the function and nightly. The *archive* is every other ordinary row: replayed monthly, before a
release, and after a relevant kernel, coercion, transport, CPU-path or Excel-build change.

**A function's ordinary rows may move to the archive when all of these hold, and are recorded:**

1. Its portfolio is in place (section 9.1): the axes are declared, the canaries hold every
   declared pair and cell or list the holes, and the batches are captured and verify on the
   reference class with zero open clusters.
2. **Range is preserved:** every typed pair and regime cell the leaving rows hold is held by the
   canaries. This is a count, checked by the tool that writes the move.
3. **Nothing the bank saw goes unseen.** The function's kernel history is replayed as in section
   3.4 (22 builds took about three minutes here): for every past commit that changed a bank row,
   the canaries or the batches see it too. A leaving row that was the only one to see a fix
   becomes a canary (`regression`). Where an old commit no longer builds against today's
   workspace, the replay covers the commits that do, and two checks stand in for the rest: every
   row of the function's discrepancy history is protected anyway, and the canaries see every
   one-line mutant of the kernel that the full bank sees (section 3.4's second measurement).
4. The tiers' dwell: two exact full replays at least 30 days apart with no loss between them.
5. The plan's detection criterion, written before it is measured, and restoration demonstrated
   from the evidence revision.
6. The move is a manifest change that lists the rows by identity, with before and after counts of
   rows, pairs, cells, replay seconds and bytes. The owner adopts the rule with this design and
   decides the first move (ISEVEN, PF.6); later moves follow the rule and are reviewed like any
   other commit.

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
  Canaries      1,412 rows · 17 signatures · typed 968 of 968 · cells 498 of 510   all match
                former mismatches 406 · cluster representatives 7 · holes 12 (list)
  Full bank     71,359 rows · 2 signatures · typed 14 of 968 · cells 61 of 510      all match
  Batches       6 batches · 11.8 M invocations · 11.6 M distinct · 307 discrepancies in 3 open clusters
                small-exhaustive   4,294,290   exhaustive: every n <= 64, every k <= n, ...      9
                uniform-control    1,000,000   sampled: n uniform 1..3,999, ...                  0
  Classes       reference: hard x87, AMD-23-96 (Excel's Ryzen)   canaries 1,412 of 1,412 · batches 82 of 82 chunks
                hard x87, AMD-23-1 (EPYC)      13 rows equal the reference reading; credited once GB.W compares the two
                hard x87, INTEL-6-60           12 rows await an Intel Excel reading (dc-ymjf.7)
                soft-amd (browser, ARM)        6 rows differ from the reference (dc-d24r4)
```

(The canary and batch figures in this sketch are placeholders. The full bank's line is
classifier version 1 on today's bank (section 4.2). The class lines are the 13 rows of plan appendix B, which are known and not
yet banked.)

- The table of all functions gains two sortable columns: **cells** (held of declared, or held
  alone with a mark where none are declared) and **batch invocations**. A function with 57,066
  rows and one signature then looks like what it is.
- The claim line travels with every batch count, and discrepancies stay a count beside the total,
  as plan section 6.2 rules.
- The class lines use the words of section 7: "await an Intel Excel reading" and "differ from the
  reference", each with its owning bead. No red for a row that awaits.

**Data.** The reference counts stay where they are, and other classes get their own file:

- `crates/calc-func/witness-status.tsv` keeps one row per (function, bank) with the reference
  meaning. It gains the bank value `canary` and eight columns at its end: `signatures`,
  `typed`, `typed_declared`, `strata`, `strata_declared`, `cells`, `cells_declared` (`-` without
  an axes file) and `platform_class` (the class of section 7 that the line was judged on). The
  first seven are written by `witness judge` since PF.1 (`-` on a line no judge has rewritten
  since); `platform_class` comes with PF.3's class key and the `canary` bank with PF.2a's
  format. Its existing column `class` (the worst severity: exact, last_bit,
  numeric, gross, structural) keeps its name and meaning. Its three readers key or filter by
  column name and by `bank == full` (the judge's writer in `tools/xtask-harness/src/witness.rs`,
  keyed by function and bank; `refresh_function_bank.py`; `bank_counts` in
  `tools/xtask-harness/src/site/marketing.rs`), so a `canary` line and new columns change none of
  their totals. PF.1 shows that with before and after totals.
- For a function dc-xado4 tags (it reaches F2XM1, FYL2X, FPATAN or FPTAN), the witness-status
  line is written only from a run on the reference class or a class credited to it (section 7).
  A run on any other class writes its line to the new **`crates/calc-func/class-status.tsv`**,
  one row per (function, layer, platform class), layer `canary` or `full`: `function`, `layer`,
  `platform_class`, `backend`, `rows`, `equal_reference`, `differs`, `read_on_class`,
  `matched_on_class`, `owning_bead`, `commit`. Rows that differ and have no Excel reading of
  their class are the awaiting ones (`differs` minus `read_on_class`). A function no class
  changes has no class lines, and any host's run writes its reference line. Batch class lines
  are in `batch-status.tsv` (plan section 6.2, GB.8).
- An example of why this matters: the committed LN line (1,672 of 1,685 matched, 13 `last_bit`)
  was judged on dna-koderbot, the Intel host, at `0377801b` (dc-ymjf.2.155, which moved LN from
  exact to last_bit; its Agent-Log names the host). The x87 atlas finds Intel hardware differing
  from Excel's AMD readings on 13 LN witnesses (`docs/x87-atlas/CLAIMS.md`,
  `X87.FYL2X.INTEL-6-60.VALUE-model-witnesses`). If those are the same 13 rows, the reference
  headline counts Intel-class differences as failures. (EXP's 11 `last_bit` rows were judged on
  the EPYC host, dc-j9k.65, so they are not of this kind.) PF.3 rejudges the tagged functions on
  AMD and says.
- The refresh script adds one constant, `PORTFOLIO`, beside `BANK` and `FUZZ`, and the panel
  code adds the block. `/status` gets three totals: functions with a portfolio in place, canary
  rows, and rows awaiting an Intel reading.

## 7. Platform classes

**One implementation.** The calculation code never asks which processor it runs on. CalcFunc's
x87 backend is chosen when the crate is built (dc-gj1cr.9, [x87 in
CalcFunc](x87-in-calc-func.md), "Backends"), and `excel_numeric::backend_name()` names it:

| `backend_name()` | Exactly specified operations | Who answers F2XM1, FYL2X, FPATAN, FPTAN | Built with |
|---|---|---|---|
| `hard` | hardware | the processor | x86-64, the default |
| `hybrid-amd`, `hybrid-intel` | hardware | the software AMD or Intel model | x86-64 with `x87-amd` or `x87-intel` |
| `soft-amd` | software | the software AMD model | wasm32, ARM, every other target; x86-64 with `soft-x87` |
| `soft-intel` | software | the software Intel model | `x87-intel` off x86-64, or with `soft-x87` |

The exactly specified operations give the same bits in hardware and software, so `hybrid-amd`
and `soft-amd` are one class for results, and so are the two Intel ones. The software AMD model is
today the exact value rounded once (the `Soft` reference, which is not selectable), because the
atlas has not yet measured an AMD host; it improves in place as dc-as2q1 learns AMD's
instructions. The Intel models follow the
processor's steps; their counts and known misses are in
[CLAIMS.md](../x87-atlas/CLAIMS.md).

The only CPUID reads in `crates/calc-func/src` are in `#[cfg(test)]` code that decides whether a
test compares against the processor (`soft87.rs`, module `hardware`; `x87_cpu.rs`). The rule is
mechanical (PF.3): xtask's os-imports scan (`tools/xtask/src/arch.rs`), which covers the non-test
code of every portable package and skips `tests/` and `#[cfg(test)]` items, denies the processor
checks listed under `processor_checks` in `architecture.json`: `__cpuid`, `__cpuid_count`,
`_xgetbv`, the `is_*_feature_detected!` macros, the `#[target_feature]` function attribute (also
inside `cfg_attr`) and a `cpuid` or `xgetbv` instruction in an `asm!`. `cfg(target_feature = ...)`
stays allowed: it is a choice made when building. The fixture `tools/xtask/tests/fixtures/os_imports`
holds one case of each, and the test `calc_func_x87_backends_ask_the_processor_only_in_tests`
scans `excel_numeric` and finds its two CPUID reads only in test code.

**The class key.** A class is the backend and, where the processor answers the four, the
processor class of the x87 atlas (`docs/x87-atlas/HARNESS.md`: the host key is a SHA-256 over
vendor, family, model, stepping, CPUID leaf 1 EAX, brand string, hypervisor vendor, microcode
revision and operating system, and a class such as `INTEL-6-60` labels host keys whose answers
agree). Under a hypervisor CPUID reports the host's model, so the class is read from the
fingerprint, not assumed from the machine. The OS C runtime is recorded with every run; product
code calls the ported runtime routines (`crt_libm.rs`, `crt_pow.rs`), so today it changes no
result. Written as `hard/AMD-23-96`, `hard/INTEL-6-60`, `soft-amd`, `soft-intel`.

**Which functions have classes.** Only those that reach one of the four instructions, directly or
through a helper: dc-xado4 tags them from the static call graph and from the counting backend
(`Counting<B>`) run over each function's banks and canaries. Every other function gives the same
bits on every class; it has one set of counts and no class lines.

| Class | What it is | What a difference from the AMD reading means |
|---|---|---|
| Reference: `hard/AMD-23-96` | Hard x87 on the Ryzen that runs Excel (Windows, UCRT) | A discrepancy: a cluster, a bead, a fix |
| `hard/AMD-23-1` | Hard x87 on the EPYC Linux host | Credited to the reference only where GB.W (dc-sjhqw) has shown the two agree; until then a difference awaits our run on the Ryzen (GB.4-win, dc-sa2p6) |
| `hard/INTEL-6-60` | Hard x87 on an Intel Haswell (dna-koderbot, under KVM) | Not known. Excel on Intel runs the same instructions we run, so the likely reading is our Intel answer. The row **awaits an Intel Excel reading** (dc-ymjf.7) |
| `soft-amd` | The browser, ARM, `soft-x87`, `x87-amd` | A difference from the reference whose cause is the AMD model (dc-as2q1); owned there and by dc-d24r4, shown as "differs from the reference", never folded into the reference count |
| `soft-intel` | `x87-intel`: a compatibility mode | Judged against Intel Excel readings where they exist; shown only when a lane runs it |

For last-bit purposes the function on each class is its own subject of evidence, as the owner put
it: SIN on AMD and SIN on Intel have separate counts, and one code path.

**A row's states in a non-reference class:**

- *equal to the reference*: our answer on this class equals Excel's AMD reading. Credited as
  agreeing with the reference on this input; it says nothing about Excel on this class.
- *awaiting*: our answer differs from the AMD reading and no Excel reading exists for this class.
  It is neither a pass, since no Excel on this class has said so (provenance before value), nor a
  failure, since no Excel answer contradicts it.
- *matched* or *mismatched on this class*: once an Excel of this class has been read. The reading
  carries its CPU, and a mismatch is then a discrepancy of that class like any other.
- *differs from the reference* (`soft-amd`): no Excel runs this class; its target is the
  reference.

**How this sits with the headline rule.** The corpus headline is unchanged: a formula cell
matches the recorded Excel value or it fails, and a refusal fails, over all formula cells. A
corpus run names its class in its header, and reference counts come from the reference class.
The bank, canary and batch counts on the page are the reference class's. The other classes are
shown under them and are never folded into them, in either direction: awaiting rows do not lower
the function's reference count and are not counted as matched anywhere.

**Noting and queueing.** A row whose Excel answer is known to depend on the class carries
`class-sensitive` in its `why`, and an Excel reading of another CPU class sits in its `other`
list (section 8). Our own answers per class are engine data: they stay in `class-status.tsv` and
in the Intel input files. For Intel, the rows of each function go into one input file for `cargo
xtask witness read --inputs`, which freezes our Intel answer as the prediction; an Intel Windows
machine with Excel runs it under dc-ymjf.7. One bead per function family, not one per row.
The files are `crates/calc-func/class-inputs/INTEL-6-60/<F>.json` (PF.3): BINOM.DIST's 12 rows of
appendix B with an Intel difference and LN's 13 vendor-dependent inputs (`x87_cpu.rs`), each with
the AMD reading it differs from. Run on dna-koderbot at `503b012b8`, `witness read --inputs` froze
our Intel answers before stopping at the Excel step: 12 of 12 and 13 of 13 differ from the AMD
reading, by exactly the units recorded (BINOM.DIST -830 to +1,792 ulp; LN one unit toward zero).

**The first entries** are the 13 rows of plan appendix B. On `hard/AMD-23-1` all 13 equal Excel's
reading (fsf2, comment on dc-ymjf.7 of 2026-12-05); they count as the reference's once our engine
has run them on the Ryzen (dc-sa2p6, or dc-as2q1 part B) or GB.W has shown the two classes agree.
On `hard/INTEL-6-60` 12 differ and await an Intel Excel reading; on `soft-amd` 6 differed at
`27a49f1e0` (dc-d24r4) and none do at `503b012b8` (PF.3, `fuzz batch diff --after-soft-x87` on
dna-koderbot: soft-amd gives Excel's AMD reading on all 13 rows, and on LN's 13 vendor-dependent
inputs).

**What the tag buys the next implementation.** A Python or C# port that uses its platform's
`log` will differ on exactly the kind of row the tag marks. The fixture tells it so before it
goes looking for a defect, and the runner's tier mode (section 8) counts those rows apart.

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
| Canaries, one file per function | `dnacalc-witness-set/2` with profile `canary/1` (below) | Any JSON reader, one line at a time |
| Axes, one file per function | `dnacalc-axes/1`: named strata with conditions (section 3.1) | The reference classifier |
| Batches | `dnacalc-gen/1` recipes; `dnacalc-batch-manifest/1` digests and listed rows | The reference generator in Python (standard library only, `tools/calc-verdict/tests/fixtures/generator/`), or a port checked against its golden vectors |
| Index | `MANIFEST.tsv`: path, SHA-256, rows, classifier version, Excel keys | Anything |
| Specification | One document, [`docs/reference/function-test-kit.md`](../reference/function-test-kit.md): the value form, the set format, the canary profile, the axes language, the classifier and the two judging modes, with a JSON Schema and a reference reader, classifier and runner in plain Python (standard library only) | A person |

**Why a version 2.** `dnacalc-witness-set/1` cannot carry the canaries without breaking: a JSON
string is a number when it looks like `"0x"` and 16 hex digits and text otherwise, so the text
`"0x3ff0000000000000"` cannot be written (TEXT, VALUE, HEX2DEC, LEN would meet it); text is a
plain JSON string, so a lone UTF-16 surrogate either fails the parser (`serde_json`, Swift) or is
silently replaced (Go, jq); arguments, results and spilled arrays use three different encodings,
and errors are written by Rust variant names (`"Num"`, `"Div0"`); `selection` is a string; and
rows carry `calc_func`, our engine's failing output. Omitted arguments and literal forms need
tokens too. Version 2 fixes them once:

- **Lines.** One JSON object per line. Line 1 is the header: `format`, `profile`, `function`,
  `aliases`, `readings`, and in a canary file `classifier`, `axes` (the axes file's revision),
  `selection` (seed, tool revision, evidence revision) and `coverage` (rows, signatures, pairs and
  pairs declared, cells and cells declared, the holes). Every further line is one row, in canary
  order. Adding a row adds a line.
- **Values** are the typed form of `tools/calc-verdict/src/typed.rs`, which the verdict path and
  the corpus capture records already use, for arguments and results alike:
  `{"number": "<16 hex digits of the binary64 bits>"}`, `{"text": "<4 hex digits per UTF-16 code
  unit>"}` (lone surrogates, CR and LF included, so no JSON parser rewrites them),
  `{"logical": true}`, `{"error": "<name>"}`, `{"empty": true}` for a blank, and
  `{"array": {"rows": r, "columns": c, "cells": [...]}}` in row-major order. Arguments add
  `{"missing": true}` for an omitted argument. The fourteen error names are the typed form's
  (`null`, `div0`, `value`, `ref`, `name`, `num`, `na`, `busy`, `getting_data`, `spill`, `calc`,
  `field`, `blocked`, `connect`); the specification gives Excel's display text beside each
  (`#DIV/0!` for `div0`), and the reference reader prints those. One encoding serves the
  verdicts, the captures and the kit, and no Rust name appears in it.
- **A reading** carries `id`, `excel_build`, the CPU (vendor, family, model, brand string), `os`,
  `bitness`, `capture_date`, the Excel key of plan section 5.1, and the invocation context the
  witness path already records (`input_transport`, `input_sheet_state`, `locale`,
  `decimal_separator`, `thousands_separator`, `date_system`, `compatibility_version`,
  `calculation_clock`, `addins_open`, `defined_names`, `cell_layout`). Rows asked under different
  contexts belong to different readings.
- **A row** carries `id` (16 hex digits of the SHA-256 of the canonical function, arguments, forms
  and reading context, so it can be recomputed and identity survives reordering), `args`, `forms`
  (optional: one per argument, `cell` for a value in a cell or an array in a range, `literal` for
  a literal or an array constant in the formula; absent means every argument is in cells, which is
  how the reading path places them), `expected`, `reading`, `other` (optional: further Excel
  readings of the same invocation, each `{"reading", "expected"}`, from another CPU class,
  another build, or a re-read that disagreed), `why`, and `provenance` (optional).
- **`why`** is a closed list of durable reasons: `pair`, `cell`, `edge:<axis stratum>`, `random`,
  `regression` (the row once differed from Excel, including the sole witness of a past fix),
  `representative` (of a discrepancy cluster), `conflict`, `class-sensitive`, `lesson:<name>`,
  `note:<Handbook note id>`, `usage`. Tracker ids, commits and run locators are DnaCalc's
  bookkeeping, not facts about the function: they go in `provenance` (`bead`, `commit`,
  `locator`), which another implementation may ignore.
- **No engine output.** Our answers, failing or per class, stay in DnaCalc's ledgers and status
  files.
- **No stored formula.** The reader renders the worksheet formula from the function, the
  arguments and their forms (`=BINOM.DIST(A1,A2,A3,A4)` with the four cells' values, or the
  literals), so it can never disagree with the row.

One row of BINOM.DIST in version 2 (fsp1's prototype rewritten, section 3.5):

```
{"id":"3088812f36f5717d","args":[{"number":"3ff0000000000000"},{"number":"4028000000000000"},{"number":"3fd33333333337e5"},{"number":"0000000000000000"}],"expected":{"number":"3fb239195d02359b"},"reading":"r1","why":["pair","cell"]}
```

calc-verdict's `WitnessSet::decode` reads versions 1 and 2 through one decoder, so the judge, `pin`
and `read` keep one route. The banks stay in version 1 until a mechanical rewrite is worth it.

**Two judging modes.** The reference runner judges a file in `exact` mode (every bit: what an
implementation that runs Excel's x87 sequences must pass) or in `tiers` mode: each row as exact,
last_bit (up to 4 ulp), numeric (up to 1,024), gross or structural, by the severity rules of
calc-verdict's witness module, with `class-sensitive` rows counted apart. An implementation on
its platform's IEEE library will show last-bit and some numeric differences (BINOM.DIST's Intel
rows differ by up to 1,792 ulp); its regressions are the gross and structural ones.

**Versions.** Each file names its format and profile versions. The kit is released as a dated
snapshot (a tag and the manifest). A reading is never edited: a new Excel build adds readings,
and a disagreement becomes a `conflict` row with both.

**Curation.**

- *Who adds.* The selector proposes; a lane reviews the diff and commits it with the bead. The
  batch path adds cluster representatives through the existing harvest. A Handbook note adds its
  example.
- *Who prunes.* Nobody prunes a protected row: the protected identities are an append-only ledger
  beside the files, and a keeper check fails if one is missing from the active set. An
  unprotected filler may be replaced only by the selector, when the classifier or the axes
  change, with before and after coverage in the commit.
- *How a change is reviewed.* As a text diff, with four mechanical checks: the header's coverage
  recomputes from the rows; every id recomputes; every row's reading is listed with an Excel key;
  no protected identity is gone.
- *When Excel changes.* Canaries are few enough to re-read whole on a new build. Batches follow
  plan section 5.5.
- *The Handbook.* A numbered note cites the canary ids that show it, and a canary cites the note
  in its `why`. A function's Handbook page shows the same portfolio block as the Function Bank,
  from the same data. The narrative says why Excel does it; the fixture is the proof that it does.

**Where the files live.** They are authored in this repository, beside the code they test:
`crates/calc-func/tests/canaries/<FUNCTION>.jsonl` and `<FUNCTION>.axes.json`. The pinned sets in
`tests/witnesses/` become generated: the first 120 rows. They are published as the Handbook's
versioned test suites, which its charter already promises (item 4: versioned, hash-manifested,
downloadable, oracle-stamped), through the Handbook's existing `data/` projection, which rebuilds
from a pinned DnaCalc commit (`data/calcfunc/pin.json`); a dated snapshot is a Handbook release.
For a function with a canary file the Handbook's battery (`data/battery/`, OxFunc's own answers,
no Excel) is superseded. At 223 bytes a row the full sweep is 34 to 56 MB of text by the estimate
of section 3.5; if the first three sweep families extrapolate above 100 MB, the canary files move
to their own repository and this one keeps the pinned prefix.

## 9. The sweep

### 9.1 When a function's portfolio is in place

| | Condition | Shown by |
|---|---|---|
| P1 | The axes are declared and reviewed | The axes file, with unreachable cells and reasons |
| P2 | The canary file is committed: every pair held, every declared cell at quota, every protected identity present, the holes listed with reasons; every row has an Excel reading at a known key | The coverage header, recomputed |
| P3 | The canaries are judged on the reference class; for a function dc-xado4 tags, also on each class we run, with the class lines written, class-sensitive rows tagged and the Intel input file written | `witness-status.tsv` and `class-status.tsv` |
| P4 | Batches: an exhaustive typed grid or the reason none applies; a sampled control; an edge walk at every declared numeric boundary; every applicable lesson. All captured at the reference key and verified offline; discrepancies re-asked, banked and clustered. A function of section 3.6 records that batches do not apply | `batch-status.tsv` |
| P5 | Sensitivity measured on the function's own history where it has one, and on a few one-line mutants where the kernel branches: the changes its canaries see, the changes its batches see, the misses listed | A table as in section 3.4 |
| P6 | The dashboard block and the Handbook links are generated from committed data | The page |
| P7 | The replay decision is recorded: full replay stays, or the archive move of section 5 (over 20,000 bank rows only) | The manifest |

States on the page: none, canaries only, batches only, in place, in place with open clusters.

### 9.2 The binomial family today

Measured by fsp1 at `8e12d4160`.

| | BINOM.DIST | BINOMDIST | BINOM.INV | CRITBINOM | BINOM.DIST.RANGE | NEGBINOM.DIST | NEGBINOMDIST |
|---|---|---|---|---|---|---|---|
| Bank rows, all matching on dna-koderbot | 71,359 | 3,275 | 2,308 | 1,420 | 1,224 | 3,864 | 1,804 |
| Signatures / cells (v0) | 2 / 38 | 17 / 1,591 | 1 / 212 | 1 / 60 | 1 / 28 | 17 / 1,662 | 1 / 18 |
| Typed or error arguments in the bank | none | yes | none | none | none | yes | none |
| Error results in the bank | none | 2,558 | 633 | 48 | 610 | 2,619 | none |
| Pinned rows | 120 | none | 120 | 120 | 120 | 120 | 120 |
| P1 axes | prototype (fsp1) | no | no | no | no | no | no |
| P2 canary file | no | no | no | no | no | no | no |
| P3 classes | 13 rows known, not banked | no | no | no | no | no | no |
| P4 batches: call lines in the reviewed recipes | 8 | 7 | 6 | 6 | 7 | 4 | 1 |
| P4 captured manifests in the repository | none | none | none | none | none | none | none |
| P5 sensitivity | section 3.4 and plan 9.4, for the family as a whole | | | | | | |

None of the seven is in place. The recipes exist and are reviewed, the detection measurements
exist, and the bank supplies candidates for every numeric cell it holds. What is missing is the
axes files, the typed and edge cells for five of the seven (readings to request), the canary
files, the class lines, and the captured manifests that GB.3a brings.

**At the end of PF.3 and PF.4's first pass (pf3, 2026-12-06).** P1 and P2 hold for all seven:
five axes files and five canary files (aliases share), 4,425 canary rows, cells held of declared
510 of 510 (BINOM.DIST, BINOMDIST), 486 of 486 (BINOM.INV, CRITBINOM), 522 of 522
(BINOM.DIST.RANGE), 648 of 648 (NEGBINOM.DIST), 324 of 324 (NEGBINOMDIST). P3 has begun:
`class-status.tsv` holds BINOM.DIST's full bank on `hard/INTEL-6-60`, 71,359 of 71,359 equal to
the reference reading, and `class-inputs/INTEL-6-60/BINOM.DIST.json` holds the 12 appendix-B rows
that await an Intel reading; the canaries are not yet judged per class and no soft-amd line is
written. P4: no manifest is captured at a full Excel key (dc-t0kqx); `batch run --verify-only
--status` writes `batch-status.tsv` once one is. P6: the Function Bank block and the `/status`
totals are generated from these files. None of the seven is in place yet; P4 decides.

### 9.2a The aggregate family (PF.8, lane pfc1, 2026-12-08)

The thirteen aggregates have their axes and canary files, every row read from Excel 16.0.20625
(Touchstone bulk, en-ZA) or taken from the bank. What the first family taught the sweep:

- **Forms are real.** SUM("1") is 1 and SUM of a cell holding "1" is 0; the kit carries a row's
  forms in its tokens (`{"literal": ...}`, `{"range": ...}`, a plain list for an array
  expression) and the witness route evaluates them so. touchstone/1 writes text and logicals in
  the formula (`S`, `B`) and arrays as expressions (`mRxC`); a number or an error in the
  formula, an omitted argument and calls of more than 32 arguments stay holes (dc-p0pvr).
- **An array expression holds no blank.** Excel reads a blank cell gathered by CHOOSE as 0
  (AVERAGE of such {blank, 4} is 2; over the same range, 4), so the literal form of an array
  asks 0 where its range has a blank.
- **Variadic functions** declare positions (the first three arguments and the last) and their
  cells use `count`, `total`, `product`, `least`, `greatest`, `largest` and `smallest`.
- **Readings carry the user locale.** Without it calc-func refused "50%", "12:00" and
  "2020-01-01" as not modelled; with en-ZA it predicts Excel's answers.
- **A lesson found here reached another family.** AVERAGE first showed that a literal coerced to
  #VALUE! wins over an error a cell holds; mapped with `canary requests --only-inputs`, 8 of the
  13 aggregates and 17 of 26 variadic statistics functions had it wrong (fixed, 208497d1d and
  1960c95f5; 173 differing rows banked in the lane's folder).
- **Edge rows that state a lesson must be protected.** The selector drops an unprotected row
  whose kinds others hold; MINA's file lost its blank-range row and missed a mutant until the
  no-number rows became `lesson:no-number`.

| | Canary rows | Typed held of declared | Cells | Judged |
|---|---:|---|---|---|
| SUM, AVERAGE, AVERAGEA | 591, 584, 577 | 2,270 of 3,048 | 68 of 68 | all matched |
| MAX, MIN, MAXA, MINA | 558, 554, 561, 557 | 2,270 of 3,048 | 43 of 43 | all matched |
| PRODUCT, SUMPRODUCT, SUMSQ | 556, 555, 561 | 2,270 of 3,048 | 38, 38, 43 of the same | all matched |
| COUNT, COUNTA | 517, 517 | 2,270 of 3,048 | 3 of 3 | all matched |
| COUNTBLANK | 59 | 22 of 36 | 2 of 2 | 55 of 59 (lifting over an array, dc-8zpu8) |

P5: fourteen one-line mutants of the kernels; the canary files see 13, the full banks 3 (all
three also seen by the canaries). Of eight past fixes replayed by reversing their diff on
today's tree, four apply: the canaries see dc-j9k.417 (SUMPRODUCT) that the bank does not; the
Lotus-mode fix (dc-4oy5) and the spaced-date coercion (dc-h8xb0) are seen by neither, being a
sheet option and text-to-number behaviour outside these canaries. P7: every aggregate bank is
under 20,000 rows, so full replay stays. Bytes: 3,178,380 for 6,747 rows (471 a row, of which
the header's hole list is about 30 KB a file); the thirteen are the widest functions of the
catalogue (four positions, 22 kinds), so they bound the sweep from above at about 245 KB a
function.

### 9.3 Order

The catalogue's priority order (`docs/fuzz/order.tsv`: usage score x complexity score), taken by
its `family` column, because one set of axes, one lesson and one recipe serve all the siblings.
(Its `kernel_file` column does not group families: VLOOKUP, MATCH, HLOOKUP and SUMPRODUCT all map
to `soft87.rs`.) Families in the order of their first function: text_format (TEXT, rank 1),
aggregate (SUM, 2), host_facts (CELL, 4), dates (DATEVALUE, 7), lookup (VLOOKUP, 8), financial
(XIRR, 10), conditional (COUNTIF, 13), rounding (ROUND, 14), offset (16), subtotal (18), logical
(20), text_functions (CONCATENATE, 24).

Three adjustments to that order:

- Functions whose Excel answers depend on the locale or the date settings (TEXT and the number
  formatters, VALUE and the text parsers, DATEVALUE and TIMEVALUE) wait for GB.W (dc-sjhqw), which
  adds `user_culture` and `Application.International` to the Excel key (plan section 5.1). Readings
  taken before would have to be taken again.
- host_facts, offset and the other functions of section 3.6 take their canaries from the
  catalogue oracle.
- A large family is split by explicit function lists in its beads.

So the first sweep family is **aggregate** (SUM, MAX, MIN, AVERAGE, SUMPRODUCT, COUNTA, COUNT,
PRODUCT, SUMSQ, AVERAGEA, MINA, MAXA, COUNTBLANK): no locale, and the first real test of forms,
since an aggregate coerces a literal and a cell differently. Then, after GB.W, the number-to-text
part of text_format (TEXT, FIXED, DOLLAR, USDOLLAR, BAHTTEXT, VALUETOTEXT, ARRAYTOTEXT) and its
text-to-number part (VALUE, NUMBERVALUE). Canaries go first in every family: they need only the
witness-set format and the reading path, while batches for TEXT, SUM, VALUE, VLOOKUP and the other
high-usage functions wait for the language extensions of plan section 12. The sweep is low
priority and never displaces a fix lane; one family is one lane's work.

### 9.4 Milestones

Each is sized for one lane. PF.1 to PF.4 are the tooling, PF.5 on are the sweep. The kit is used
without our Rust (PF.7) right after the first canary files, before the sweep writes many more.

- **PF.1 · Classifier version 1 and range in the judge.** Linux, no Excel. The classifier of
  section 3.1 with its specification, the axes language and BINOM.DIST's axes file, a Python
  reference, and the port to calc-verdict (portable, tested natively and in the browsers).
  `witness judge` writes the seven range columns (PF.3 adds `platform_class`, PF.2a the `canary`
  bank); the totals of the three readers are unchanged before and after. The table of section 4.2 measured
  again under version 1, beside version 0, at a named evidence revision.
- **PF.2a · `dnacalc-witness-set/2` and the selector.** After PF.1. Linux. The format of section
  8 with its JSON Schema and Python reader; one decoder for versions 1 and 2 in calc-verdict;
  `cargo xtask fuzz canary select --func F` from the axes, the bank, the sweep records and the
  ledgers, deterministic (two runs, same bytes); reading requests with frozen predictions for
  empty pairs and cells; the four review checks. Shown on BINOM.DIST from the bank and the 120
  declared-edge rows: rows, pairs, cells, and the twelve mutants of section 3.4 (275 rows saw 8).
- **PF.2b · The seven binomial canary files.** After PF.2a. Linux; Touchstone at bulk priority.
  Excel readings for the edge and typed rows; seven files (BINOMDIST in BINOM.DIST's file as an
  alias if Excel answers them identically), every pair and cell held or listed as a hole; section
  3.4's two measurements repeated on the files (to beat: bank 2 of 12 mutants and 2 of 12 fixes).
- **PF.3 · Platform classes.** After PF.1 and dc-xado4's tag. Intel Linux, AMD Linux and wasm; no
  Excel. The class key in judge and batch reports; `class-status.tsv`; witness-status lines of
  tagged functions only from the reference or a credited class; the no-processor-check scan in
  `arch.rs`, with a failing case first; LN rejudged on AMD (are its 13 last-bit rows, judged on
  the Intel host, Intel-class?); the 13 appendix-B rows as section 7 states them, with the Intel
  input file for dc-ymjf.7.
- **PF.4 · The Function Bank block.** After GB.8, PF.1, PF.2b and PF.3. Linux. The data and the
  page as section 6 describes; the totals reconcile with the status files; the binomial family
  shows all three parts.
- **PF.5 · The pinned prefix.** After PF.2b. Linux. `witness pin` takes the canary order where a
  canary file exists; pairs held by the 120 pins before and after, per function; no protected pin
  is lost; BINOMDIST pinned.
- **PF.6 · The first archive move: ISEVEN.** After PF.2a and GB.3a. ISEVEN's axes and canary file,
  its batches captured, then the conditions of section 5, with ERF.PRECISE as the dense control;
  the owner decides.
- **PF.7 · The kit, used without our Rust.** After PF.2b. A dated snapshot with its manifest, the
  implementer's guide, and the plain-Python runner with both modes; BINOM.DIST (numbers) and
  NEGBINOM.DIST (whose bank has text, blank and error arguments) implemented in plain Python for
  the purpose and judged against their canary files, counts per tier. **PF.7b**, after PF.7 and GB.3a: the runner verifies a captured batch chunk.
- **PF.8 · Sweep: the aggregates.** After PF.2b and PF.7. Linux; Touchstone at bulk priority. The
  thirteen functions of 9.3: axes, canaries with both forms, reading requests, P1 to P3 and P5 to
  P7 recorded per function, holes listed; batches wait for plan section 12.
- **PF.9 · Sweep: number to text.** After PF.2b, PF.7 and GB.W. TEXT, FIXED, DOLLAR, USDOLLAR,
  BAHTTEXT, VALUETOTEXT, ARRAYTOTEXT; as PF.8.
- **PF.10 · Sweep: text to number.** After PF.2b, PF.7 and GB.W. VALUE, NUMBERVALUE; as PF.8.
- **G.1 · Last-bit guide entry** (`docs/research/last-bit-guide.md`): bank counts do not show a
  last-bit fix (section 3.4: 10 of 12 fixes changed no row of 84,131).

Windows or Excel is needed for: the reading requests (Touchstone, from Linux), batch capture (the
scheduled runner), the Ryzen run that credits the EPYC class (GB.4-win), and Intel Excel readings
(an Intel Windows machine, dc-ymjf.7).

## 10. Review and what changed

xr1 reviewed fsp1's version read-only (commits `e7ed52e53`, `5213826f3`, `9cf598da1`). Every
finding was checked against the code before it was taken.

| Finding | Resolution |
|---|---|
| 1, must fix: version 1 of the witness set is not language-neutral (number and text collide, lone surrogates, three encodings, Rust error names, `calc_func`) and the proposed extensions break its decoder | Section 8: `dnacalc-witness-set/2` with the typed value form of `typed.rs`, `missing`, `forms`, the full invocation context, no engine fields; one decoder for both versions |
| 2, must fix: `witness-status.tsv` already has a column `class`, and per-class rows would break its three readers | Section 6: the new column is `platform_class`; non-reference classes go to `class-status.tsv`; witness-status keeps one row per (function, bank) |
| 3, must fix: section 7 predates xp1's backends (`40b7c708f`): a `#[cfg(test)]` CPUID read exists, the rule needs scan code, there are five selectable backends, the key lacks microcode and hypervisor, and the 13 rows ran on EPYC, not the Ryzen | Section 7 rewritten: `backend_name()`, the atlas host key and class labels, the scan extended to processor checks outside test code, EPYC credited to the reference only after GB.W or the Ryzen run |
| 4, should fix: the v0 cell product explodes; history lowers effective cells | Sections 3.1 and 4.1: 18 numeric strata; typed pairs of kinds and declared regime cells counted apart; effective cells dropped |
| 5, should fix: `kernel_file` does not group families; TEXT and VALUE need GB.W | Section 9.3: the `family` column, explicit lists, the aggregates first, the locale families after GB.W |
| 6, should fix: the kit needs two judging modes, a rule for volatile, random and workbook functions, real sizes; PF.2 is too big and PF.7 too late; PF.3 needs dc-xado4 | Sections 8 (modes), 3.6, 3.5 (measured 223 bytes a row); PF.2 split into PF.2a and PF.2b, PF.7 right after PF.2b, PF.3 after dc-xado4 |
| 7, should fix: the archive conditions are too heavy for small banks and for commits that no longer build; quota 4 buys nothing; tracker ids in `why`; axes must be data | Section 5 (over 20,000 rows only, a fallback, the owner adopts the rule and the first move); quota 2; `provenance`; axes files |
| Note: the proposal cited the first commit | The bead proposal cites this revision |

The seven questions fsp1 left open, as decided here:

1. **Every former mismatch, literally?** All stay in the active replay set; the curated file
   takes a stratified 256 at most of a wholesale cluster (section 3.3).
2. **Where the files live?** Here, published through the Handbook; a repository of their own if
   the first families extrapolate above 100 MB (section 8).
3. **Quotas?** 1, 2 and 4 (section 3.3); the measurement saw nothing more with 4 or 8.
4. **Software x87 wording?** `soft-amd` rows that differ are shown as "differ from the
   reference" under their own class line and owned by dc-as2q1 and dc-d24r4; never folded into
   the reference count (section 7).
5. **Who reviews the axes?** The lane that writes them, in the commit diff, checked by mutants
   where the kernel branches; the Handbook shows them as the function's domain and edges (3.1).
6. **Error names?** The typed form's names, the encoding the verdict path already uses, with
   Excel's display texts in the specification and in the reader's output. xr1 preferred the
   display texts in the file; one encoding across verdicts, captures and kit was judged leaner
   (section 8).
7. **A random remainder?** 24 seeded rows per function, a control, not a claim (section 3.3).

Still open for the owner: the 100 MB threshold of section 8, and the adoption of the archive
rule with PF.6.

## Appendix. Reproducing the measurements

fsp1's on dna-koderbot (Intel Haswell under KVM), 2026-12-06, engine `8e12d4160` unless a commit
is named; scratch material in `~/codex-runs/fsp1/`. fsp2's on the same host at `5a21cdb7f`;
scratch in `~/codex-runs/fsp2/work/`. Neither is part of the repository.

| What | Command | Result |
|---|---|---|
| Bank rows as judged | `cargo xtask witness judge --bank full --func <F> --report <json> --trace <jsonl>` for BINOM.DIST, ISEVEN, SIN and the six other binomial functions | 71,359 of 71,359; 57,066 of 57,066; 2,141 of 2,141; BINOMDIST 3,275; BINOM.INV 2,308; CRITBINOM 1,420; BINOM.DIST.RANGE 1,224; NEGBINOM.DIST 3,864; NEGBINOMDIST 1,804; all matching |
| Diversity, version 0 | `python3 div/diversity.py <F> full-bank=<trace> pinned=<pinned file>`, and `--function-axes` for BINOM.DIST | Section 4.2 |
| Twelve fixes | `hist/run_hist.sh`: `git archive <rev>` of the three calculation crates before and after each fix, one probe source, one target folder (the archive must be unpacked with fresh file times, or cargo reuses the previous build); `python3 hist/canary_power.py` | 22 distinct builds, 84,131 distinct rows each; section 3.4. As a check on the route, the builds of 2026-11-25 and 2026-12-05 differ on 552 rows (BINOM.DIST 317, BINOMDIST 130, NEGBINOM.DIST 102, NEGBINOMDIST 2, BINOM.DIST.RANGE 1), through commits outside the twelve |
| Twelve mutants | `python3 hist/mutants.py`, then `python3 div/canary_proto.py <quota>` over its saved outputs | Section 3.4; M2 changes 4,838 bank rows and M6 58,453; the other ten change no bank row. Six of those ten change 1 to 8 of the 120 declared-edge rows |
| Prototype canary file | `python3 div/canary_proto.py 4` | 662 rows, 261 cells, 590 pairs; `div/BINOM.DIST.canary-prototype.json`, 217,466 bytes |
| The prototype in version 2 (fsp2) | `python3 -I work/convert_proto.py <prototype> <out.jsonl>` | 662 rows, 147,874 bytes (223 a row), 21,475 gzipped; the prototype file gzips to 20,603 |
| Banks over 20,000 rows (fsp2) | `awk -F'\t' '$2=="full" && $4>20000' crates/calc-func/witness-status.tsv` | 41 of 506 functions, 3,200,931 of 4,794,410 full-bank rows |
| Processor checks in product code (fsp2) | `grep -rn "cpuid\|is_x86_feature_detected\|target_feature" crates/calc-func/src crates/calc-value/src crates/calc-engine/src` | One line, `soft87.rs`, inside `#[cfg(all(test, target_arch = "x86_64"))] mod hardware`; `x87_cpu.rs` is included by `excel_numeric/mod.rs` under `#[cfg(test)]` |
| Who wrote the LN and EXP status lines (fsp2) | `git log -1 -S"<line>" -- crates/calc-func/witness-status.tsv`, then the commit's `Agent-Log` trailer | LN: `095bf1f11`, dna-koderbot (Intel); EXP: `4e0e957f3`, dna-firehorse (AMD EPYC) |
