# Engine improvement and optimization campaign

Epic: dc-h25d7. Source: [the engine review of December 2026](DNA-Calc-Engine-Review.md), also as a [page](DNA-Calc-Engine-Review.html).

The owner's request, 22 December 2026: start carefully. Repairs and baselines come first, the corpus tests guard correctness, and performance tests cover both corpus files and our own cases. Optimizations follow only where the measurements support them, and every result stays bit-exact with Excel.

## Where the findings stand

Each finding was written as a test that states the right answer and run in a debug build at 2dd2bd5eb on 22 December 2026. All 16 tested findings are still present. None had been fixed since the review's newer snapshot, because nothing in calc-fml or calc-engine changed after it.

The tests are in `crates/calc-engine/tests/engine_review.rs`, each ignored with its bead. F2's and A2's are in their beads, because they need calc-fml's private test helpers. Run them with:

```
cargo test -p calc-engine --test engine_review -- --ignored
```

| Finding | What goes wrong | Bead |
|---|---|---|
| B1 | Two formulas over different sheet spans can share one binding: 6 and 6 instead of 6 and 5 | dc-05w1k |
| B2 | `SUM([Qty])` in a second table gives the first table's sum | dc-05w1k |
| G1 | A formula stops following a cell it still depends on: 11 instead of 14 | dc-s9rw2 |
| G2 | After calculating one sheet, the engine reports no work while another sheet is out of date | dc-ubtbx |
| G3 | A resized table does not reach the formulas that read it. The desktop hides this by rebuilding the engine | dc-gxxk3 |
| A3 | That rebuild sets the thread count back to one | dc-gxxk3 |
| G4 | A blank merged area does not block a spill | dc-0hs9q |
| N1 | A calculation made for a save ignores precision as displayed | dc-c9oeh |
| N2 | Under that setting, a new number format leaves the old rounded number | dc-c9oeh |
| R1 | Copying a formula turns `SUM(Ja:Ma!$A$1)` into `SUM($A$1)` | dc-pt9uz |
| R2 | `SUM(Data!C:C)` is read as R1C1 on entry | dc-acjxx |
| R3 | An accented letter before a forced add-in call moves its prefix | dc-z5d6w |
| F1 | `SUM(INDIRECT("B2:B3")*10)` gives 55 instead of 100 when B3 is calculated late | dc-6l85e |
| F2 | MAP called through a name in LET fails when a cell is late | dc-ns39b |
| F3 | WEEKNUM over an array gives 11 or #NUM! depending on how the work is sliced | dc-nkkyu |
| A2 | A full formula trace does not say it left steps out | dc-jbvqq |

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

   Each recalculation is split into start, evaluate and publish. Asking whether every result is current becomes its own phase, because the review found that it grows with the square too. Work is counted as well as timed: cells visited and formulas compiled do not vary with the machine.
2. **Corpus files** (dc-tfm6e). Twenty workbooks, the same ones the scorecard against Excel needs (dc-f4ueu). Among them are three that already reach a two-minute limit on repeated scans: dc-6hmir scans what each formula read, close to the cost the review measured, and dc-4ctsy and dc-8im1j scan the reach of spills.
3. **How often it matters** (dc-0oaox). Over the whole corpus, count where each optimization could apply and why a candidate is refused. A quadratic case that no real workbook has comes last.
4. **The recorded baseline** (dc-zf3n3). In a quiet window on dna-koderbot, with the correctness counts of the same commit beside the times.

**Exit:** two runs agree within the clock's known spread, every timed value is checked, and the figures are in this file.

### Stage 3: three optimizations, each on its own

| | What it saves | Review | Bead |
|---|---|---|---|
| Shared sum | The same range added up once, not once for each formula | 499 ms against 16 ms at 1,024 rows | dc-flmmy |
| One number varies | Compiling each formula of a column that differs in one number | Start of 74 ms against 13 ms at 4,096 rows | dc-gvr0l |
| What-if tables | Working out the affected cells again for every scenario | Not measured | dc-o2rgq |

The review would try the shared sum first, and so would I. The corpus count may change that.

Each bead says when to stop. The rules for all three:

- The ordinary calculation stays, and is used whenever a condition is not met.
- No new arithmetic: the same additions in the same order. Excel's last bits depend on the order.
- Before landing, `cargo xtask corpus --oracle --profile perf` and `cargo xtask witness judge --bank full --profile perf` give the same counts as debug, and no other shape is slower.

**Exit:** each optimization has landed with its measurements here, or was stopped with the reason here.

### Later

- Resuming and updating prepared work, and faster machine code for hot regions (stages 3 and 4 of the review). Decide after stage 3.
- Compiling an app to a stand-alone calculation (dc-4qod7), the review's direction the owner singled out. See [the App as a calculation](../../design/front-end/APP_AS_CALCULATION.md).
- Proofs in Lean or TLA+ stay outside the product crates (dc-jb6wd, dc-c9xia). One idea is worth using now: the test for G1 compares the index with a slow scan, which is the property the review proves.

## Baseline figures

None yet (dc-zf3n3).
