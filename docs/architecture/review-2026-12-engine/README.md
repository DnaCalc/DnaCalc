# Engine improvement and optimization campaign

Epic: dc-h25d7. Source: [the engine review of December 2026](DNA-Calc-Engine-Review.md), also as a [page](DNA-Calc-Engine-Review.html).

The owner's request, 22 December 2026: start carefully. Repairs and baselines come first, the corpus tests guard correctness, and performance tests cover both corpus files and our own cases. Optimizations follow only where the measurements support them, and every result stays bit-exact with Excel.

## Where the findings stand

Each finding was written as a test that states the right answer and run in a debug build at 2dd2bd5eb on 22 December 2026. All 16 tested findings were still present then. None had been fixed since the review's newer snapshot, because nothing in calc-fml or calc-engine changed after it.

All but A2 were repaired the same day, and their tests now run with the ordinary ones, in `crates/calc-engine/tests/engine_review.rs`. F2's is `review_f2_a_function_valued_map_waits_in_place` in `crates/calc-fml/src/eval/run/tests/retry.rs`, because it needs calc-fml's private helpers. A2's is in its bead. Run them with:

```
cargo test -p calc-engine --test engine_review
cargo test -p calc-fml --lib retry
```

| Finding | What went wrong | Bead | State |
|---|---|---|---|
| B1 | Two formulas over different sheet spans can share one binding: 6 and 6 instead of 6 and 5 | dc-05w1k | repaired |
| B2 | `SUM([Qty])` in a second table gives the first table's sum | dc-05w1k | repaired |
| G1 | A formula stops following a cell it still depends on: 11 instead of 14 | dc-s9rw2 | repaired |
| G2 | After calculating one sheet, the engine reports no work while another sheet is out of date | dc-ubtbx | repaired |
| G3 | A resized table does not reach the formulas that read it. The desktop hides this by rebuilding the engine | dc-gxxk3 | repaired |
| A3 | That rebuild sets the thread count back to one | dc-gxxk3 | repaired |
| G4 | A blank merged area does not block a spill | dc-0hs9q | repaired |
| N1 | A calculation made for a save ignores precision as displayed | dc-c9oeh | repaired |
| N2 | Under that setting, a new number format leaves the old rounded number | dc-c9oeh | repaired |
| R1 | Copying a formula turns `SUM(Ja:Ma!$A$1)` into `SUM($A$1)` | dc-pt9uz | repaired |
| R2 | `SUM(Data!C:C)` is read as R1C1 on entry | dc-acjxx | repaired |
| R3 | An accented letter before a forced add-in call moves its prefix | dc-z5d6w | repaired |
| F1 | `SUM(INDIRECT("B2:B3")*10)` gives 55 instead of 100 when B3 is calculated late | dc-6l85e | repaired |
| F2 | MAP called through a name in LET fails when a cell is late | dc-ns39b | repaired |
| F3 | WEEKNUM over an array gives 11 or #NUM! depending on how the work is sliced | dc-nkkyu | repaired |
| A2 | A full formula trace does not say it left steps out | dc-jbvqq | open |

One doubt: B1's example names its sheets A, B and C. Excel may read such names in an unquoted span as something other than sheets (dc-0qa7k), so its expected 6 and 5 need Excel's answer. The fault itself does not: the two formulas share a binding, and the traced calculation separates them.

Not tested as faults:

- **G5** is a question for Excel (dc-9a6gq). The test prints what we do: (1, 1) without a reader of the circle, (0, 1) with one, as the review saw. We place readers of a circle by a rule measured in Excel (dc-01coz), but that measurement left out cells that refer only to themselves.
- **A1** needs a caller that hands the engine two different workbooks in one calculation, and **A4** needs an order of live-data messages that the owners exclude. The review calls neither a product fault, and no bead was filed.
- **Four resource risks** were read from the code and not seen to fail (dc-rjkxs).

## The order

### Stage 1: repairs

The wrong answers above come before any optimization. An optimization that reuses a binding or a dependency would otherwise build on B1, B2 or G1 and hide them.

- First: dc-05w1k and dc-s9rw2, which the optimizations depend on. Then dc-ubtbx, dc-0hs9q, dc-c9oeh, dc-pt9uz, dc-gxxk3, dc-acjxx, dc-z5d6w.
- F1, F2 and F3 changed `calc-fml/src/eval/run.rs` (722c723d9 and 2dab6017b). An operation over a late cell is now kept as work to run, not as a value, which is also the ground for the evaluator rework R5 and R6 (dc-hsa5.20.6 to .8).

**Exit:** every ignored test passes with its ignore removed, and the oracle corpus and the function bank have lost nothing.

### Stage 2: baselines

These run beside stage 1. They need no repair and change no calculation.

1. **Our own cases** (dc-mml26). `cargo xtask bench --growth` has nine shapes, and none is the case the review found to be quadratic. The new ones:

   | Shape | Formula | Asks |
   |---|---|---|
   | share, share-helper | `B2/SUM(B$1:B$n)`, and the same with the sum in one cell | Is a shared sum calculated once? |
   | prefix | `SUM(B$1:B2)` | Growing ranges |
   | window | `SUM(B1:B12)` moving down | Overlapping ranges |
   | literal, fixed | `A2*2, A3*3`, and `A2*2, A3*2` | What one differing number costs |
   | table | a what-if data table | What each scenario prepares again |
   | exact | VLOOKUP with FALSE for a different key in each row | How far the shared key column is searched |

   Each recalculation is split into start, evaluate and publish. Asking whether every result is current becomes its own phase, because the review found that it grows with the square too. Work is counted as well as timed: cells visited and formulas compiled do not vary with the machine.
2. **Corpus files** (dc-tfm6e). The twenty are listed with their hashes in [bench-corpus-twenty.tsv](../../../tools/xtask-harness/bench-corpus-twenty.tsv), with a cell to edit in each. The scorecard against Excel (dc-f4ueu) uses the same ones. All have Excel answers. At `47b4ae93c` one run of all twenty finished with none failed. The run before it, at `676ca1883`, failed five of them (AppalPay, Capacity_rates, customers, Proforma.SeaBreeze and SkyGen) for one reason: the bench set no clock, so `NOW()` and `TODAY()` were refused. It now uses the clock of the Excel capture, as `cargo xtask compare` does.
   The three files that reach a two-minute limit on opening (dc-6hmir, dc-4ctsy, dc-8im1j) are not among them. They hold macros and have no Excel answers, which the bench needs. Time them with the opening check they were found with.
3. **How often it matters** (dc-0oaox). Counted, below.
4. **The recorded baseline** (dc-zf3n3). In a quiet window on dna-koderbot, with the correctness counts of the same commit beside the times.

**Exit:** two runs agree within the clock's known spread, every timed value is checked, and the figures are in this file.

### Stage 3: four optimizations, each on its own

In the order the corpus count gives:

| | What it saves | Evidence | Bead |
|---|---|---|---|
| 1. What-if tables ([landed](#what-if-tables-landed-dc-o2rgq)) | Working out the affected cells again for every scenario | Few workbooks, but the worst single case found | dc-o2rgq |
| 2. Repeated lookups ([landed](#repeated-lookups-landed-dc-69lqt)) | Searching the same column from the top for each exact lookup | 68 workbooks search over a million cells | dc-69lqt |
| 3. Shared sum | The same range added up once, not once for each formula | Review: 499 ms against 16 ms at 1,024 rows. Corpus: 2 workbooks save over 100,000 cells | dc-flmmy |
| 4. One number varies | Compiling each formula of a column that differs in one number | Review: start of 74 ms against 13 ms at 4,096 rows. Corpus: at most 561 formulas in one workbook | dc-gvr0l |

The review would try the shared sum first, and so did this plan until the count. Repeated lookups are not in the review. The baseline (dc-zf3n3) can still change the order: these are counts, not times. In particular, profile SkyGen first, because dc-o2rgq saves only the working out of the affected cells and not their calculation.

**Repeated lookups first stopped by its stop rule (dc-69lqt, 23 December 2026).** The search was not where most of the time went in either workbook that was profiled. Share of the time inside a recalculation, one thread, profile perf at 69bdf2edf, the same in two runs:

| | customers.xlsx | AppalPay200112.xlsx |
|---|---:|---:|
| Search (`first_hit`) | 26% | 10% |
| Checking that each result's reads are current (`certificate_valid_at`) | 34% | 3% |
| Recording what each result read (`span_versions_at`) | 14% | 1% |
| Ordering the formulas (`begin_recalc`) | 4 to 7% | 71 to 74% |
| Rest | 20% | 14% |

The two larger causes were repaired first, each under its own bead. Times are the medians of seven rounds with the old and the new version run in turn, one thread, on a machine that was busy with other work; in each row the slowest new run is faster than the fastest old one.

| | Old | New |
|---|---:|---:|
| AppalPay200112.xlsx, full recalculation | 3.46 s | 1.04 s |
| AppalPay200112.xlsx, one-cell edit | 0.59 s | 0.35 s |
| customers.xlsx, full recalculation | 2.13 s | 1.01 s |
| customers.xlsx, one-cell edit | 0.52 s | 0.25 s |

- **Ordering a workbook with a cycle: landed (dc-h25d7.1).** AppalPay's cycle is real in the text of its formulas, and does not come from an out-of-date dynamic dependency: two sheets look each other up through whole named tables, and each table contains the column that does the looking up. With a cycle, the engine worked on every pair of a cell and a formula that reads it: 6.1 million pairs, for 487 shared ranges with 43,461 entries. It now handles each shared range once, and gives the same order and the same cycles. Ordering takes 0.05 s of a full recalculation, where it took 2.59 s.
- **Checking what formulas read: landed (dc-h25d7.2).** For each area a formula reads, the engine walks the formulas in it, once to record their versions and again at each check. Formulas that read the same area now share the walk, for as long as none of the formulas in the area waits to be calculated and none of their results changes (`span_memo.rs`). The recorded versions are the same. In a debug build, each shared answer is compared with the walk. The `share` growth shape at 4,000 formulas takes 5.6 s of processor time for a full recalculation where it took 14.8 s, and 0.18 s to save where it took 1.74 s. No other shape changed by more than the clock's spread.

Each bead says when to stop. The rules for all four:

- The ordinary calculation stays, and is used whenever a condition is not met.
- No new arithmetic: the same additions in the same order. Excel's last bits depend on the order.
- Before landing, `cargo xtask corpus --oracle --profile perf` and `cargo xtask witness judge --bank full --profile perf` give the same counts as debug, and no other shape is slower.

**Exit:** each optimization has landed with its measurements here, or was stopped with the reason here.

### Later

- Resuming and updating prepared work, and faster machine code for hot regions (stages 3 and 4 of the review). Decide after stage 3.
- Compiling an app to a stand-alone calculation (dc-4qod7), the review's direction the owner singled out. See [the App as a calculation](../../design/front-end/APP_AS_CALCULATION.md).
- Proofs in Lean or TLA+ stay outside the product crates (dc-jb6wd, dc-c9xia). One idea is worth using now: the test for G1 compares the index with a slow scan, which is the property the review proves.

## How often each optimization could apply

Counted on 22 December 2026 from the formula text of 9,557 different .xlsx workbooks (20.4 million formulas), with no calculation. 8,804 are from Enron, around 2001, so newer habits are under-represented, and .xls files were not read. Ranges are cut to the used part of the sheet.

| | Could apply | Size | Refused, or not counted |
|---|---|---|---|
| **What-if tables** | 53 tables in 18 workbooks (test files of other libraries left out) | 2,887 scenarios. At most 4.7 million formula calculations, against 212,754 formulas in those workbooks. Two workbooks account for 4.3 million | Formulas reached only through OFFSET or INDIRECT are not counted |
| **Repeated lookups** | 2.0 million exact lookups in 709 workbooks | At most 625 million cells searched. 68 workbooks search over 1 million each, 7 over 10 million | 470,000 approximate lookups already bisect. 124,000 lookup and conditional calls had a range that the text does not give |
| **Shared sum** | 166,519 formulas in 674 workbooks take the same function over the same range as another | 2.8 million cells saved in all. 30 workbooks save over 10,000, 2 over 100,000, none a million | 20% of the saving is refused by the first version's conditions: one sheet, and every cell a number |
| **One number varies** | 26,482 of 588,169 distinct formulas, in 1,990 workbooks | 26 workbooks have 100 or more, the most is 561 | 13,012 more have the number outside plain arithmetic, and 32,202 differ in several numbers |

- **Lookup cells are an upper limit.** A search stops at the first match, so the real number is lower.
- **Conditional sums** (SUMIF, COUNTIF and their relatives) visit up to 226 million cells, half of them in one workbook. Decide on them after the lookups.
- **Overlapping ranges** matter more than identical ones: sums and their relatives visit 44.0 million cells, of which 16.7 million are different. Growing and sliding ranges are most of the rest, and dc-flmmy does not cover them.
- **One number, in time:** the review's own figures give about 15 microseconds for each formula compiled, so the best workbook in the corpus would save under 10 ms. Of the ten slow public
  workbooks (755,000 formulas), one has two such formulas and the others none. Stopped for that reason on 25 December
  (dc-gvr0l).

The scan and its output are on dna-koderbot in `~/codex-runs/engine-campaign`.

## Growth by work count (dc-mml26)

At `4860c5ded` two Linux runs of `cargo xtask bench --growth --counts --timeout 7200 --out <dir>`
gave [byte-identical counts](growth-counts.tsv) for 51 shape and rung pairs, 153 recalculations and
612 phases per run. Use separate directories and compare `counts.tsv` after both runs exit successfully.
Each run checked 420,006 cells (every formula, spill member and table output) after initial calculation, full calculation,
the edit, reopening the saved cache and recalculating the save. Only calculated values pass a calculation
check. No clock baseline was taken.

Each row below gives cell visits during the **first evaluation**. Growth describes these three rungs.
The TSV also gives start, publish and current for all three calculations, with compilation counts in
each phase. The regular timing run retains the longer ladder for the smaller workloads.

| Shape | 1,000 | 4,000 | 16,000 | Observed growth |
|---|---:|---:|---:|---|
| chain | 4,997 | 19,997 | 79,997 | linear |
| fan | 2,000 | 8,000 | 32,000 | linear |
| lookup | 11,978 | 55,906 | 255,618 | roughly n log n |
| sumifs | 201,000 | 804,000 | 3,216,000 | linear |
| column | 1,048,577,000 | 4,194,308,000 | 16,777,232,000 | linear |
| spill | 6,001 | 24,001 | 96,001 | linear |
| volatile | 2,000 | 8,000 | 32,000 | linear |
| sheets | 4,997 | 19,997 | 79,997 | linear |
| distinct | 3,000 | 12,000 | 48,000 | linear |
| share | 1,010,999 | 16,043,999 | 256,175,999 | quadratic |
| share-helper | 13,003 | 52,003 | 208,003 | linear |
| prefix | 501,500 | 8,006,000 | 128,024,000 | quadratic |
| window | 12,934 | 51,934 | 207,934 | linear |
| literal | 2,000 | 8,000 | 32,000 | linear |
| fixed | 2,000 | 8,000 | 32,000 | linear |
| table | 1,006,003 | 16,024,003 | 256,096,003 | quadratic |
| exact | 4,255 | 16,255 | 64,255 | linear |
| lookup-table | 3,755 | 14,255 | 56,255 | linear |

Visits count pending and scheduled formulas, dependency closure members, evaluations, cell reads,
formula producers inspected for version checks, staged results installed and freshness requests.
A read counts cells delivered in a run, including batched lookahead and compressed blanks. Thus
`column` includes the whole column even though most blanks arrive together. These counts describe
logical work at those sites. They do not measure allocations or CPU instructions. Compilations count
worksheet formulas passed to the compiler after template reuse. The growth child alone enables the
counters and folds in each worker's totals after its work.

`share` and `share-helper` were counted again on 24 December 2026, after dc-h25d7.2. Before it, their first
evaluation at 16,000 visited 1,024,112,000 and 240,001. No other count changed.

Every shape was counted again on 24 December 2026 with the lookup index (dc-69lqt), and `lookup-table`
was added. Only `exact` changed: before, it visited 627,216, 8,512,320 and 130,071,808.

At 16,000 rows, `literal` compiled 16,000 formulas at start and `fixed` compiled 1.
Checking freshness took 256,048,000 visits for `share` and 80,001 for `share-helper`.
Both use B = 2 × A and choose A1 to make the sum a power of two before and after the edit, so
every quotient is exactly representable. Prefix and window sum numeric inputs. A separate trial with
a formula in every B cell exceeded the 900-second limit for the 16,000-row prefix.
The what-if table certified 1 of 16,001 results (the source formula).
Its scenario results were all calculated and checked independently of certification.

## Repeated lookups: landed (dc-69lqt)

After dc-h25d7.1 and dc-h25d7.2 the search was the largest cost in 7 of 12 workbooks profiled again: 47% of
a recalculation in customers.xlsx, 30% in AppalPay200112.xlsx, and up to 93%. So the bead was taken up again.

The first exact lookup over a range reads it as before. From the second on, a lookup asks an index of what
earlier ones have read, and reads on only when its value is not there (`lines.rs` in calc-engine,
`lookup/index.rs` in calc-func). It gives the first match by the same rules for case, wildcards, errors, blanks
and numbers. The index lives for one recalculation, and is dropped whenever a value it may hold changes. It is
not used while a cycle iterates, for a linked workbook, or where reading a cell does more than give a value.

Medians in seconds, seven rounds in turn (two for the first row), one thread, on an idle machine:

| Workbook | Full, old | Full, new | Edit, old | Edit, new |
|---|---:|---:|---:|---:|
| ec6aff85... | 20.64 | 1.08 | 0.001 | 0.001 |
| MayActivityDriver (daren_farmer 5802) | 0.754 | 0.038 | 0.735 | 0.039 |
| NA Master Global Contract Report (scott_neal 38690) | 1.146 | 0.304 | 0.010 | 0.011 |
| customers (louise_kitchen 24174) | 0.652 | 0.277 | 0.163 | 0.083 |
| AppalPay200112 (chris_germany) | 0.577 | 0.357 | 0.186 | 0.125 |
| StructuredRefs-lots-with-lookups | 0.452 | 0.083 | 0.454 | 0.077 |
| Trader-Book template (kam_keiser 17832) | 0.277 | 0.025 | 0.277 | 0.026 |
| AppalPay200112 with iteration on (index not used) | 0.453 | 0.450 | 0.259 | 0.261 |

The last one's rebuild has a median 6% higher (0.945 and 1.004 s); the two ranges overlap.

Correctness: the oracle corpus has no mismatch and no refusal in 156 workbooks; the full bank report is the same
in every value with and without the index (4,979,825 of 4,982,165 rows); the 81 Excel engine cases are unchanged.
`crates/calc-engine/tests/lookup_index.rs` calculates random workbooks with and without the index and compares
values and the cells each result is certified as having read. Of twelve deliberate mistakes it finds eight. The
other four remove a safeguard that another one covers, or one that only drops an index early.

## What-if tables: landed (dc-o2rgq)

The profile of SkyGen's first calculation changed what was worth doing. Its 1,239 table cells work with
three groups of input cells, and a group reaches some 3,100 formulas on average.

| Cost in the table cells | Share of the time before |
|---|---|
| Working out the affected formulas again for each table cell, the bead's subject | 1% |
| Looking at all of them again for each area a formula reads | 82% |

So the set is worked out once for each group, and is also held in cell order, so that an area finds its
members without looking at the whole set. No value is shared between table cells.

Counts over the first 4,900 of the 4,956 table cells of four SkyGen calculations (first, full, an edit and
the edit back):

| | Before | After |
|---|---:|---:|
| Sets worked out | 4,900 | 11 |
| Set members looked at | 84,891,247,217 | 103,099,178 |
| Areas read | 26,706,659 | 26,706,659 |
| Formula evaluations in table cells | 5,217,296 | 5,217,296 |

SkyGen's times in seconds, on a busy 16-core machine, before and after taken alternately. A workbook with
what-if tables is calculated on one thread.

| First calculation | Round 1 | Round 2 | Round 3 |
|---|---:|---:|---:|
| Before (`676ca1883`) | 475 | 571 | 517 |
| After (`47b4ae93c`) | 71 | 40 | 53 |

The `table` shape of our own cases works its set out once in a calculation, where it did so once for each
table cell. Its members looked at grow with the rows and no longer with their square. The first calculation
of 16,000 rows took 177 and 152 s before (a third run was stopped at 300 s), and 0.2, 1.4 and 0.2 s after.

| Rows | Sets worked out, two calculations | Members looked at |
|---:|---:|---:|
| 1,000 | 2,000 → 2 | 4,004,000 → 4,000 |
| 4,000 | 8,000 → 2 | 64,016,000 → 16,000 |

These counts come from a temporary program with the two versions of the engine. `growth-counts.tsv` holds
the counts of the timing baseline below.

- **Answers:** all 24,492 formula values of the four calculations are the same bits, and SkyGen's 6,123
  cells match Excel before and after. The oracle corpus (78,368 of 78,392 pass) and the function bank
  (4,981,318 of 4,982,165 rows) are unchanged.
- **No gain elsewhere:** the other two of the twenty with what-if tables have 6 and 126 scenarios. Their
  times, taken alternately, differ by less than the clock's spread.
- **What is left** in SkyGen is the calculation of the formulas themselves: 92% of the time in its table
  cells. Finding the affected cells of an area is now 8%.
- **Not changed:** a table whose formula reads a whole column that holds an affected cell still reads that
  column one row at a time. SkyGen reads 1.3 cells at a time on average.

## Shared sum: landed (dc-flmmy)

The first SUM of a whole range in a recalculation adds up as before and leaves its total, the total before
its last number, and the blank cells it met. The next SUM of the same range takes them and records the same
read. Nothing is kept by a read that met an error or did more than give values, during iteration, over a
linked workbook, by a formula inside the range, or by a spill that reads the cells it fills. Any change
that could alter a value drops all totals, by the rules of the lookup index.

Asking whether many results are up to date looked through the shared range once for each result.
`EngineState::validation` asks for many against one state, and looks once.

| Cells visited, 16,000 formulas | Before | After |
|---|---:|---:|
| `share`, full recalculation | 256,175,999 | 207,998 |
| `share`, freshness check | 256,048,000 | 79,999 |
| `share-helper`, full recalculation, before and after | 208,003 | 208,003 |
| `column`, full recalculation | 16,777,232,000 | 1,080,575 |

`column` gains too, because its formulas also sum one range, a whole column. The counts of every other shape
are the same. Times on dna-koderbot, the two programs in turn, medians of four:

| Seconds, 16,000 formulas | Before | After |
|---|---:|---:|
| `share`, full recalculation | 21.86 | 0.22 |
| `share`, one edit | 20.99 | 0.14 |
| `column`, full recalculation | 0.25 | 0.18 |

- **No shape is slower** beyond the clock's spread, and neither are the corpus workbooks timed. They hardly gain
  either: the count found only two workbooks that save over 100,000 cells.
- **Test:** random workbooks are calculated with shared sums and with every sum added up, and the values, the cells
  read and the dependencies are compared. Of seven deliberate mistakes it finds five. The other two each remove one
  precaution (a formula inside its range; a spill that reads its own cells), and no generated workbook gave a
  wrong result without it.
- **Correctness:** the corpus (78,368 of 78,392), the function bank and the Excel cases lost nothing.
- **Not covered:** AVERAGE, COUNT and the other functions of a range, a SUM of several arguments, and ranges
  that overlap without being equal (`prefix`).

The tables under "Growth by work count" are from before this step; `growth-counts.tsv` holds the counts after it.

## Ten slow public workbooks (dc-h25d7.6)

Of 3,700 workbooks from the public web, about 1 in 150 took more than 87 s for one full calculation. Ten of them are
worked through here. They are named by the first eight digits of their hash, because their licence is unknown; the
files stay out of the repositories. The table gives the seconds to open one and calculate it twice, one thread, on
dna-koderbot, one run each on a machine with other work, so a few per cent mean nothing.

| Workbook | Before | d4f284aa0 | 815e0583d | 9a1fd8e69 |
|---|---:|---:|---:|---:|
| 0962f784 | over 240 | 13.9 | 13.9 | 14.8 |
| 1268b889 | over 240 | about 115 | 60.9 | 42.0 |
| 1d84331b | over 240 | 4.7 | 4.6 | 4.6 |
| 4be1cbbb | 161 | 35.7 | 20.2 | 19.8 |
| 4c44e222 | 159 | 34.0 | 19.1 | 19.1 |
| 614ef562 | 133 | 29.6 | 16.1 | 15.8 |
| 624a200d | 9 | 9.5 | 1.4 | 1.3 |
| 65f64401 | 39 | 14.7 | 14.6 | 15.7 |
| 6bb9756f | over 240 | 54.6 | 8.1 | 7.7 |
| 8ee7781d | 33 | | 26.2 | 27.6 |

- **What was slow is growth:** work that grew with the square of a column's length, where a range was walked, copied
  or listed again for every formula that reads it. The growth shapes had not shown it, as each of them has one kind of
  range.
- **Growing sums** (`SUM(A$1:A500)` down a column, or to the right along a row) had two such places. The certificate
  of a range now starts from the one held for the range without its last row or column. And a cell is listed with the
  smallest range of each line of ranges that grow from the same cells; each range leads to the next
  (`ReverseIndex::larger_group`). In 1268b889, with some 82,000 such sums, working out the order went from 9.3 s to
  1.9 s, and the peak memory from 1,342 to 644 MB.
- **A list of criteria** (`COUNTIF(range, list)`) reads its range once for the whole list.
- **Exact lookups** use the shared index also over the cells a link has saved of a workbook that is not open. Over an
  open one they search, because there a result must say whether it read a saved cell.
- **Values:** `evaluations.json` of `compare --dna-only` is identical before and after the second and the third column
  of changes, for all ten. For the first, eight were compared with the old program, and the two it could not finish
  equal the values Excel saved, bit for bit. The corpus and the bank count as before.

Two later batches: `COUNTIF` with a list of criteria tests equal cells once, and consecutive reads of single cells
are recorded as one (65f64401 from 14.7 to 8.4 s, 8ee7781d from 27 to 21 s, 4be1cbbb to 17.5 s, 4c44e222 to 16.0 s
in the measure of the table).

### As the app calculates them

`compare` keeps more than the app does, so its times are not what a person waits for. These are the seconds in the
app's own session on 25 December, one thread, the means of two runs, with other work on the machine. "Entry" is a
constant typed into an empty cell that no formula reads. F9 with nothing changed takes about as long as an entry.

| Workbook | Open | Calculate everything | Entry, at 91acf7950 | Entry, at fab7a8b4f |
|---|---:|---:|---:|---:|
| 0962f784 | 1.8 | 5.6 | 0.16 | 0.13 |
| 1268b889 | 3.3 | 8.4 | about 13 | 8.1 |
| 1d84331b | 1.6 | 1.2 | 0.1 | 0.1 |
| 4be1cbbb | 6.0 | 7.8 | 6.8 | 4.8 |
| 4c44e222 | 5.2 | 7.6 | 6.5 | 4.7 |
| 614ef562 | 4.6 | 5.7 | 0.9 | 0.9 |
| 624a200d | 0.9 | 0.4 | 0.02 | 0.02 |
| 65f64401 | 1.8 | 3.4 | 9.4 | 2.7 |
| 6bb9756f | 2.4 | 2.5 | 0.27 | 0.27 |
| 8ee7781d | 3.2 | 18.8 | 0.4 | 0.4 |

- **Why an entry took so long in four of them:** they use volatile functions (`INDIRECT`, `OFFSET`, `CELL`, `NOW`),
  and nearly every formula depends on one, so each calculation has nearly everything to do. That is so in Excel too.
  At that time the engine did not stop at a volatile formula whose value stayed the same.
- **Finding what is due** took 70% of an entry in 65f64401: every dynamic array looked through all readers below and
  beside it, because it might spill there. Now only the arrays whose reach lies in no other array's do.
- **Certificates** took 40% in 1268b889. Its formulas read some 64,000 different, overlapping stretches of columns,
  so what was found for one stretch served no other. They now share pieces of 32 rows.

### With a clock that runs, and results that are kept (dc-h25d7.9)

The times above were too good: that program's clock stood still, while the app sets the clock before every calculation.
With a clock that runs, the seconds for one entry on 26 December, one thread, nothing else running, the means of two
runs (one for 65f64401 before):

| Workbook | Before | After |
|---|---:|---:|
| 65f64401 | 446 | 3.1 |
| 1268b889 | 48.8 | 4.6 |
| 4be1cbbb | 5.0 | 4.4 |
| 4c44e222 | 5.0 | 4.4 |
| 614ef562 | 0.91 | 0.64 |
| The other five | 0.02 to 0.38 | the same |

- **The clock:** a new time marked everything below a volatile formula, with a walk of its own for every such formula.
  Now one walk marks them all. In the two worst workbooks a full calculation gains as much.
- **Kept results:** a formula that is due only because formulas it reads were due keeps its result when they all gave
  the value they had, bit for bit (RECALC_CONTRACT.md, rule 10). Random workbooks calculated with and without this
  give the same values and the same stale marks.
- **Ordinary workbooks:** the first version made them up to 14% slower. Now a formula looks for a result to keep only
  once another in the same calculation has given its old value. Six growth shapes with 100,000 formulas take as long
  as before, within a few per cent of noise.
- **Array formulas, and waiting first (dc-h25d7.10):** an array formula whose last result is one value keeps it too.
  And a formula that comes to one not calculated yet, after everything it read before is as it was, waits for that one
  before it starts. On the master of 28 December an entry then
  takes 2.4 s in 4be1cbbb and 4c44e222 (from 4.1) and 1.3 s in 65f64401 (from 2.5). Six growth shapes with 100,000
  formulas take about as long as without it, on one thread and on eight.
  Results that fill several cells, and formulas in a circle, are still calculated each time.

**WEEKNUM beside another WEEKNUM** (F3, Excel 16.0.20729): what `=WEEKNUM(45000,30)` gives depends on the order. With
`=WEEKNUM(45000,2)` entered before it, it is 12; entered after it, #NUM!. As `=WEEKNUM(45000,30)+0*A1` it changes from
#NUM! to 12 between two full calculations with nothing edited. DNA Calc gives no answer after such a calculation, on
purpose.

## What a formula's needs could save (dc-h25d7.7)

Functions now declare which services they may ask for. The question was what the engine could gain from the combined
needs of a whole formula. Measured on 25 December, with the engine at 0db76e3ae and temporary counters:

| Possible gain | Found |
|---|---|
| **Not calculating a formula again when nothing it read has changed** | Large in a few workbooks, see below |
| Choosing what may run on several threads | Nothing: every built-in function already may. What keeps a calculation on one thread is circles, iteration and what-if tables, and spilling formulas run one by one |
| Skipping the set-up of services a formula never uses | No such set-up reaches 2% of the time in the three workbooks sampled |

A volatile function makes everything below it due, and mostly gives the same value as before. An edit does the same
where a formula in between gives the value it had. The counts are of formulas calculated after a number in the
workbook was changed; "read nothing that changed" leaves out volatile formulas and calls of user functions.

| | Edits | Formulas calculated | Read nothing that changed |
|---|---:|---:|---:|
| The ten slow workbooks | 82 | 3,643,085 | 3,431,386 (94%) |
| 400 others, drawn at random from 2,812 with 500 formulas or more | 3,407 | 2,177,994 | 1,267,738 (58%) |

- **It matters in few workbooks.** In 372 of the 400 an edit reached a formula. In 19 of those it would skip 1,000
  formulas or more, in 2 more than 10,000; ten workbooks have two thirds of the saving. Elsewhere an edit is already
  quick. In 1268b889, 4be1cbbb, 4c44e222 and 65f64401 nearly all of an entry's calculation would go.
- **An upper limit:** what is due still has to be found and put in order, and the comparison costs something.
- **It changes a rule.** RECALC_CONTRACT.md, rule 10, excluded stopping at an unchanged value. The declared needs give
  what a safe version lacks: a formula may be passed over only if everything it calls asks for nothing but values that
  stay fixed. Done in dc-h25d7.9.

## Timing baseline

Recorded on 23 December 2026 at `ef90ed1a1` (dc-zf3n3), on dna-koderbot (16 Haswell cores, Linux, rustc 1.94.1),
one thread, with nothing else running. Later steps are compared with this. Every calculated value was checked and
no run failed. Beside it, at the same commit, the oracle corpus passed 78,368 of 78,392 formula cells (14 circular
and 10 awaiting capture make up the rest), and the function bank matched 4,979,830 of 4,982,165 rows, with 462 of
509 functions exact on every counted row.

### The growth shapes

`cargo xtask bench --growth --threads 1`, twice. Processor seconds, the medians of round 1 / round 2, at each
shape's largest size.

| Shape | Formulas or rows | Open | First calculation | Full recalculation | Edit | Save |
|---|---:|---:|---:|---:|---:|---:|
| chain | 1,000,000 | 7.50 / 7.36 | 8.49 / 8.13 | 7.23 / 7.18 | 6.32 / 6.20 | 5.83 / 5.81 |
| fan | 1,000,000 | 5.51 / 5.63 | 7.16 / 7.47 | 6.97 / 6.92 | 6.59 / 6.77 | 5.95 / 5.87 |
| lookup | 1,000,000 | 9.88 / 9.89 | 34.22 / 32.63 | 34.04 / 33.64 | 29.76 / 29.79 | 11.20 / 11.20 |
| sumifs | 1,000,000 | 5.78 / 5.89 | 30.23 / 30.25 | 29.91 / 30.09 | 30.44 / 31.13 | 5.60 / 5.60 |
| column | 1,000,000 | 5.59 / 5.72 | 18.33 / 18.41 | 17.94 / 18.08 | 17.94 / 17.40 | 6.27 / 6.20 |
| spill | 1,000,000 | 10.98 / 10.84 | 10.31 / 10.18 | 9.32 / 9.08 | 9.09 / 8.36 | 11.05 / 10.91 |
| volatile | 1,000,000 | 5.78 / 5.58 | 10.03 / 9.46 | 9.31 / 8.66 | 8.95 / 8.87 | 5.91 / 5.74 |
| sheets | 1,000,000 | 8.72 / 8.36 | 9.57 / 9.24 | 7.96 / 7.37 | 7.19 / 7.00 | 6.50 / 6.48 |
| distinct | 1,000,000 | 13.53 / 13.54 | 12.37 / 12.36 | 9.41 / 9.09 | 9.08 / 9.21 | 8.49 / 8.28 |
| share | 16,000 | 0.316 / 0.309 | 144 / 121 | 138 / 125 | 151 / 133 | 24.59 / 20.73 |
| share-helper | 1,000,000 | 17.61 / 16.97 | 18.76 / 17.89 | 14.60 / 14.27 | 8.96 / 8.37 | 14.23 / 14.27 |
| prefix | 16,000 | 0.179 / 0.176 | 7.80 / 7.81 | 6.25 / 6.24 | 7.86 / 7.71 | 0.238 / 0.226 |
| window | 1,000,000 | 12.43 / 12.75 | 10.31 / 9.68 | 7.82 / 8.07 | 0.0730 / 0.0655 | 8.03 / 7.85 |
| literal | 1,000,000 | 9.90 / 9.75 | 16.89 / 17.17 | 7.08 / 6.98 | 0.0379 / 0.0374 | 9.67 / 9.51 |
| fixed | 1,000,000 | 9.46 / 9.40 | 7.11 / 7.05 | 5.74 / 5.53 | 0.0397 / 0.0388 | 8.25 / 8.19 |
| table | 16,000 | 0.0929 / 0.0933 | 0.0825 / 0.0809 | 0.0580 / 0.0583 | 0.0602 / 0.0594 | 0.125 / 0.121 |
| exact | 16,000 | 0.152 / 0.147 | 6.47 / 6.63 | 6.62 / 6.63 | 6.50 / 6.61 | 0.325 / 0.321 |

Three shapes grow faster than their size. From 4,000 to 16,000 formulas, four times as many, a full
recalculation of `share` takes 25 times as long, of `prefix` 15 times and of `exact` 14 times; saving `share`
takes 22 times as long. All the others stay close to their size.

### The twenty corpus workbooks

`cargo xtask bench` on the workbooks of [bench-corpus-twenty.tsv](../../../tools/xtask-harness/bench-corpus-twenty.tsv), four times. Wall seconds: the middle of the four
rounds' medians, with the lowest and the highest of them.

| Workbook | Formulas | Open | Rebuild | Full recalculation | One-cell edit | Peak MB |
|---|---:|---:|---:|---:|---:|---:|
| Annex-4-policy-cost-allowance-methodology-v1.25.xlsx | 10,582 | 0.436 (0.431–0.467) | 0.431 (0.419–0.446) | 0.354 (0.349–0.391) | 0.250 (0.246–0.278) | 102 |
| Annex-9-Levelisation-allowance-methodology-and-levelised-cap-levels-v1.11.xlsx | 32,880 | 0.845 (0.833–0.883) | 0.412 (0.399–0.452) | 0.316 (0.296–0.338) | 0.0625 (0.0583–0.0629) | 180 |
| Default-tariff-cap-level-v1.31.xlsx | 165,810 | 3.84 (3.75–3.92) | 3.85 (3.56–4.04) | 3.02 (2.97–3.24) | 1.46 (1.41–1.55) | 773 |
| benjamin_rogers__1035__Stock Performance Chart.xlsx | 3,175 | 0.0712 (0.0694–0.0736) | 0.323 (0.322–0.325) | 0.282 (0.278–0.307) | 0.308 (0.302–0.322) | 50 |
| benjamin_rogers__1225__SkyGen Capital Market 041200.xlsx | 6,123 | 0.0586 (0.0583–0.0592) | 9.82 (9.69–9.92) | 9.90 (9.80–9.93) | 9.93 (9.70–10.31) | 54 |
| chris_germany__1823__Dec_Daily_EST.xlsx | 3,249 | 0.0449 (0.0414–0.0492) | 0.0991 (0.0914–0.110) | 0.0485 (0.0457–0.0519) | 0.0416 (0.0399–0.0445) | 47 |
| chris_germany__2031__AppalPay200112.xlsx | 20,619 | 0.371 (0.366–0.385) | 2.39 (2.35–2.45) | 2.16 (2.15–2.20) | 0.364 (0.353–0.377) | 397 |
| chris_germany__2319__2001tran02.xlsx | 1,522 | 0.111 (0.104–0.119) | 0.0209 (0.0180–0.0244) | 0.0113 (0.0094–0.0121) | 0.0067 (0.0061–0.0078) | 49 |
| chris_stokley__3950__EES_Schedule_June1.xlsx | 3,441 | 0.0863 (0.0811–0.0939) | 0.0520 (0.0490–0.0557) | 0.0376 (0.0342–0.0406) | 0.0040 (0.0035–0.0044) | 53 |
| cooper_richey__4036__SNPI_AVE.xlsx | 2,240 | 0.0557 (0.0550–0.0579) | 0.0237 (0.0225–0.0273) | 0.0179 (0.0164–0.0203) | 0.0012 (0.0011–0.0013) | 39 |
| drew_fossum__8884__14.2MM .xlsx | 1,854 | 0.0536 (0.0535–0.0560) | 0.0310 (0.0291–0.0327) | 0.0233 (0.0215–0.0243) | 0.0161 (0.0151–0.0171) | 44 |
| joe_parks__14526__Capacity_rates.xlsx | 35,423 | 0.286 (0.279–0.294) | 0.482 (0.470–0.485) | 0.388 (0.381–0.391) | 0.210 (0.195–0.211) | 170 |
| larry_may__21650__Balance Sheet0721.xlsx | 2,768 | 0.0450 (0.0448–0.0491) | 0.0312 (0.0302–0.0322) | 0.0224 (0.0220–0.0227) | 0.0019 (0.0018–0.0022) | 41 |
| louise_kitchen__24174__customers.xlsx | 23,082 | 0.728 (0.689–0.744) | 1.30 (1.20–1.34) | 1.18 (1.11–1.23) | 0.299 (0.292–0.319) | 136 |
| mary_fischer__25392__ClearSkypavout0302.xlsx | 1,377 | 0.0265 (0.0263–0.0277) | 0.0150 (0.0148–0.0153) | 0.0116 (0.0109–0.0123) | 0.0007 (0.0007–0.0007) | 36 |
| mike_swerzbin__28058__Weekly Price Sheet 01 03 02.xlsx | 2,702 | 0.0573 (0.0547–0.0589) | 0.0379 (0.0364–0.0404) | 0.0300 (0.0294–0.0333) | 0.0152 (0.0149–0.0159) | 44 |
| monika_causholli__28173__Correlations.xlsx | 3,242 | 0.0335 (0.0323–0.0342) | 0.0739 (0.0693–0.0768) | 0.0669 (0.0642–0.0684) | 0.0098 (0.0094–0.0100) | 43 |
| phillip_allen__29437__Proforma.SeaBreeze.xlsx | 3,800 | 0.0336 (0.0321–0.0563) | 0.0391 (0.0374–0.0524) | 0.0307 (0.0284–0.0373) | 0.0157 (0.0146–0.0175) | 46 |
| vkaminski__40853__ModelingProject.xlsx | 108,815 | 1.81 (1.80–1.85) | 3.17 (3.11–3.48) | 2.48 (2.47–2.82) | 2.88 (2.76–3.11) | 538 |
| vkaminski__40923__Nordic_VAR_Module.xlsx | 26,576 | 1.26 (1.20–1.29) | 0.510 (0.505–0.582) | 0.366 (0.361–0.429) | 0.399 (0.381–0.458) | 185 |

### How far the clock can be trusted

- **Growth shapes:** half of the 320 medians differ by less than 1.7% between the rounds, and 9 by more than 10%.
  `share` at 16,000 is the widest, 10% to 19%.
- **The twenty:** two rounds were not enough. Proforma.SeaBreeze opened 64% slower in round 2, so rounds 3 and 4
  were added, and they agree with round 1. Over the four rounds the typical range is 11%, and 13 of the 80 medians
  range by more than 20%. All of those take about 0.1 s or less, but for Nordic_VAR_Module's edit (0.4 s).
- The sum of the twenty is steadier: a full recalculation of all takes 20.6 to 21.3 s.
- So a change of less than 10% in one workbook says nothing by itself. Time the old and the new version
  alternately, and look at the counts, which do not vary.
- A build ran on the machine for three minutes in round 1, during the `lookup` and `volatile` shapes. It left no
  mark on the medians.

`growth-counts.tsv` was counted again at this commit. Only its `table` rows changed: a calculation of 16,000
rows now visits 96,004 while evaluating, where it visited 256,096,003. All rounds are kept in the evidence store under
`bench/speed-baseline-20261223`.

Since 1 January 2027 the nightly build counts again each night and names what needs a tenth more work than
`growth-counts.tsv` (docs/maintenance/TESTS.md). The file was renewed that day at c36df4e74: no shape needs more work than
before, and `sumifs` visits 128,396 cells at 16,000 rows instead of 3,296,000. After a change that rightly needs more, renew it
with the `counts.tsv` of `cargo xtask bench --growth --counts` in the same commit.
