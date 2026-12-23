# The workbook fuzzer (`cargo xtask workbook-fuzz`)

It makes random workbooks and random edits, runs them through the same `HostSession` the application uses, and
checks what must hold of every workbook. No answer from Excel is needed. What fails is shrunk to a few cells,
kept as a test, and given a bead.

Functions one at a time have their own fuzzer ([function-fuzzer.md](function-fuzzer.md)), which asks Excel what a call
gives. This one asks whether DNA Calc agrees with itself about a whole workbook: that a value does not depend on
how the calculation got there. The two share `tools/smart-fuzz`.

## Use

```sh
cargo xtask workbook-fuzz run --seconds 60                 # all cores; findings in target/workbook-fuzz/findings
cargo xtask workbook-fuzz --cover run --seconds 3600       # also steered by the code each case reaches
cargo xtask workbook-fuzz check <case.json> [--property undo]
cargo xtask workbook-fuzz shrink <case.json> [--property undo]
```

A run goes on from the cases and the learning in its `--out` folder. A run says `new` for a fault that has no
bead in `tools/workbook-cases/known.tsv`, and ends with 1 when there is one.

## A case

A case is an engine scenario (`dnacalc-engine-scenario/1`, `crates/calc-host/tests/fixtures/engine/README.md`): a
small workbook and a list of steps. So `cargo xtask scenario` and `tools/excel-session/scenario-job.ps1` read it
as it is, and a case whose right answer only Excel knows goes to Excel without being rewritten.

## What is checked

| Property | What must hold | What it catches |
|---|---|---|
| sound | No panic, no failed recalculation, no step that ends the process | Crashes, broken scheduling |
| settled | After an automatic recalculation no formula is stale or without a value | Lost invalidations |
| refusal | A refused step changes nothing | Half-made edits |
| fresh | After each step the values are those of the same workbook built anew | Incremental recalculation |
| threads | Four calculation threads give what one gives | Races, order in the parallel scheduler |
| slices | A calculation stopped after every cell gives what an unbroken one gives | Suspended and resumed work |
| order | Entering cells one by one gives what entering them at once gives | Dependencies on cells entered later |
| save | The saved file opens, and calculates to the same values and formulas | Writer and reader |
| undo | Undoing every step gives each earlier state, redoing gives each later one | History |
| there-and-back | Inserting and deleting a row, or renaming a sheet and back, changes nothing | Structural edits, formula text |
| reentry | The formula text a cell shows, entered again, gives the same formula and value | The formula bar, parser and printer |

What Excel itself leaves open is not compared: arrays that contend for the same cells, circular references, and
arrays that feed themselves. These are counted as `left_out`.

## How it searches

- **Making.** Sixteen kinds of formula and twenty-four kinds of step, with few cells, few sheets and small numbers, so that
  things meet: ranges overlap, spills hit constants, a deleted row holds a precedent.
- **Learning.** Each kind of formula, step or change is an arm. The share of the next cases an arm gets
  follows what it has given for its time, findings and new behaviour, and no arm drops to nothing (`Arms`).
- **Keeping.** A case that shows something new is kept and changed further (`Corpus`). New means a new pair of steps, a new
  outcome of a kind of formula, or with `--cover` a branch of the engine no earlier case reached.
- **Starting points.** The engine scenarios with Excel answers are read at the start of every run.
- **Shrinking.** Sheets, cells, steps and parts of formulas are taken away while the same property still fails
  (`Shrinker`). A case that ends the process is shrunk in processes of its own.
- **One fault, one finding.** Shrunk cases with the same property, message, steps and kinds of formula count as one.

## What becomes of a finding

1. The shrunk case goes to `tools/workbook-cases/cases/<name>.json`, and its signature with a bead to `known.tsv`.
   `committed_cases_hold_or_have_a_bead`, in the ordinary check, replays the folder.
2. The repair takes the line out of `known.tsv`. From then on the case is a regression test.
3. If the right answer is Excel's to give, the case goes to `crates/calc-host/tests/fixtures/engine` and Excel reads it.

Long runs belong on a host with time to spare, never in the ordinary check. What they find arrives as beads.

## Models and proofs

The TLA+ models (dc-c9xia, `docs/research/state-models/`) and the Lean proofs (dc-jb6wd) settle small state machines for every
interleaving; the fuzzer runs the real engine on some. They meet in two places. A trace TLA+ finds against a
model is written as a case here, to see whether the engine does it too. And the engine's recorded waves can be checked
against the model's allowed steps, so that the model is known to describe the engine. The second is still to be built.

## What there was before

| Fuzzer or random test | Good for | Now |
|---|---|---|
| `cargo xtask fuzz readers` (dc-pun36) | Broken files: xlsx, xlsb, xls and VBA readers | Kept; moves under this command |
| `d2_review__random_sessions_agree_with_fresh_projections_and_calculations` (`calc-host/tests/round_trip.rs`) | Undo, fresh calculation, and pages followed through subscriptions | Its subscriptions are the only part not covered here |
| `incremental.rs` (`calc-host/tests`, dc-dxm, dc-2m0) | Incremental against fresh, four threads | Named cases, not random; stays |
| `make-scenarios.py` `random-dag-*`, `random-ops-*` | Random workbooks with Excel's answers | The answers stay as scenarios; the generator is superseded |
| pages against an ordered map (`calc-doc-model/src/root.rs`) | One data structure | A unit test; stays |
