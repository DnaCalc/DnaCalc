# Engine improvement and optimization campaign

Epic: dc-h25d7. Source: [the engine review of December 2026](DNA-Calc-Engine-Review.md), also as a [page](DNA-Calc-Engine-Review.html).

The owner's request, 22 December 2026: start carefully. Repairs and baselines come first, the corpus tests guard correctness, and performance tests cover both corpus files and our own cases. Optimizations follow only where the measurements support them, and every result stays bit-exact with Excel.

## Where the findings stand

Each finding was written as a test that states the right answer and run in a debug build at 2dd2bd5eb on 22 December 2026. All 16 tested findings were still present then. None had been fixed since the review's newer snapshot, because nothing in calc-fml or calc-engine changed after it.

The tests are in `crates/calc-engine/tests/engine_review.rs`. A finding's test is ignored, with its bead, until its repair; B1 to R3 below are repaired (22 December 2026) and their tests run. F2's and A2's are in their beads, because they need calc-fml's private test helpers. Run the open ones with:

```
cargo test -p calc-engine --test engine_review -- --ignored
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
| F1 | `SUM(INDIRECT("B2:B3")*10)` gives 55 instead of 100 when B3 is calculated late | dc-6l85e | open |
| F2 | MAP called through a name in LET fails when a cell is late | dc-ns39b | open |
| F3 | WEEKNUM over an array gives 11 or #NUM! depending on how the work is sliced | dc-nkkyu | open |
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
- F1, F2 and F3 change `calc-fml/src/eval/run.rs`. They wait for dc-eq4wc, the function sweep that owns that file now.
- F1's repair is also the ground for the evaluator rework R5 and R6 (dc-hsa5.20.6 to .8): a suspended operation must be kept as unfinished work, not as a value. Repair it in that direction, without starting the rework.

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
| 2. Repeated lookups | Searching the same column from the top for each exact lookup | 68 workbooks search over a million cells | dc-69lqt |
| 3. Shared sum | The same range added up once, not once for each formula | Review: 499 ms against 16 ms at 1,024 rows. Corpus: 2 workbooks save over 100,000 cells | dc-flmmy |
| 4. One number varies | Compiling each formula of a column that differs in one number | Review: start of 74 ms against 13 ms at 4,096 rows. Corpus: at most 561 formulas in one workbook | dc-gvr0l |

The review would try the shared sum first, and so did this plan until the count. Repeated lookups are not in the review. The baseline (dc-zf3n3) can still change the order: these are counts, not times. In particular, profile SkyGen first, because dc-o2rgq saves only the working out of the affected cells and not their calculation.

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
- **One number, in time:** the review's own figures give about 15 microseconds for each formula compiled, so the best workbook in the corpus would save under 10 ms.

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
| share | 4,007,000 | 64,028,000 | 1,024,112,000 | quadratic |
| share-helper | 15,001 | 60,001 | 240,001 | linear |
| prefix | 501,500 | 8,006,000 | 128,024,000 | quadratic |
| window | 12,934 | 51,934 | 207,934 | linear |
| literal | 2,000 | 8,000 | 32,000 | linear |
| fixed | 2,000 | 8,000 | 32,000 | linear |
| table | 1,006,003 | 16,024,003 | 256,096,003 | quadratic |
| exact | 627,216 | 8,512,320 | 130,071,808 | quadratic |

Visits count pending and scheduled formulas, dependency closure members, evaluations, cell reads,
formula producers inspected for version checks, staged results installed and freshness requests.
A read counts cells delivered in a run, including batched lookahead and compressed blanks. Thus
`column` includes the whole column even though most blanks arrive together. These counts describe
logical work at those sites. They do not measure allocations or CPU instructions. Compilations count
worksheet formulas passed to the compiler after template reuse. The growth child alone enables the
counters and folds in each worker's totals after its work.

At 16,000 rows, `literal` compiled 16,000 formulas at start and `fixed` compiled 1.
Checking freshness took 256,048,000 visits for `share` and 80,001 for `share-helper`.
Both use B = 2 × A and choose A1 to make the sum a power of two before and after the edit, so
every quotient is exactly representable. Prefix and window sum numeric inputs. A separate trial with
a formula in every B cell exceeded the 900-second limit for the 16,000-row prefix.
The what-if table certified 1 of 16,001 results (the source formula).
Its scenario results were all calculated and checked independently of certification.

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
the counts of `4860c5ded` still; its `table` rows need the next run of `bench --growth --counts`.

- **Answers:** all 24,492 formula values of the four calculations are the same bits, and SkyGen's 6,123
  cells match Excel before and after. The oracle corpus (78,368 of 78,392 pass) and the function bank
  (4,981,318 of 4,982,165 rows) are unchanged.
- **No gain elsewhere:** the other two of the twenty with what-if tables have 6 and 126 scenarios. Their
  times, taken alternately, differ by less than the clock's spread.
- **What is left** in SkyGen is the calculation of the formulas themselves: 92% of the time in its table
  cells. Finding the affected cells of an area is now 8%.
- **Not changed:** a table whose formula reads a whole column that holds an affected cell still reads that
  column one row at a time. SkyGen reads 1.3 cells at a time on average.

## Timing baseline

None yet (dc-zf3n3).
