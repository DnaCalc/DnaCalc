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
cargo xtask workbook-fuzz questions --corpus target/workbook-fuzz/corpus --out <dir> --count 40
cargo xtask workbook-fuzz files --seconds 600              # broken xlsx, xlsb, xls and VBA files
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
| settled | After an automatic recalculation, and after Calculate, no formula is stale or without a value; under manual calculation too a formula always shows a value, no spill covers a merged cell or one with content, and no cell shows a value that no formula gives | Lost invalidations, values lost by an edit or an undo, what a deleted spill leaves behind |
| refusal | A refused step changes nothing and gives a reason that Excel has too and that holds of the workbook, or the bead of what is still to be built; steps Excel always takes are not refused, and a part of an array is never changed | Half-made edits, missing features |
| fresh | After each step the values are those of the same workbook built anew | Incremental recalculation |
| threads | Four calculation threads give what one gives | Races, order in the parallel scheduler |
| slices | A calculation stopped after every cell gives what an unbroken one gives | Suspended and resumed work |
| loaded | Edits to the workbook opened from its file give what the same edits give where it was built | State that a file does not bring back |
| order | Entering cells one by one gives what entering them at once gives | Dependencies on cells entered later |
| save | The saved file opens, and calculates to the same values and formulas; under manual calculation it opens with the values the cells showed | Writer and reader |
| followed | A client sent only changes holds what one that asks for every cell gets | The grid's updates |
| undo | Undoing every step gives each earlier state, redoing gives each later one, no cell loses its value on the way, and under manual calculation none shows a value that it showed neither just before nor when it was last so. Looked at before anything is calculated again, which would hide it | History |
| there-and-back | Inserting and deleting a row, or renaming a sheet and back, changes nothing | Structural edits, formula text |
| reentry | The formula text a cell shows, entered again, gives the same formula and value; after every step the text read again is stored as the cell holds it, an array formula or an ordinary one | The formula bar, parser and printer |
| modelled | Each step the recalculation's scheduler takes is one the TLA+ model of the scheduler allows | Scheduling the model rules out |
| explained | A value is what a second, small evaluator reads from the formula's text and the cells shown (`fuzz/explain.rs`, some fifty functions; it says nothing where it is unsure) | A wrong value every other run agrees on |
| unasked | Under manual calculation a formula shows another value only where it was entered, was in the way or was calculated | Values that change, or stay, while a workbook is out of date by right |
| macro | A macro that takes all the steps leaves the workbook as the steps do, and undoing it brings back the workbook before it | What a macro's one undo step has to keep |
| written | After a step each formula's text is what a second, small reader of references makes of it (`fuzz/texts.rs`): moved with rows and columns, renamed, lost, or copied | A reference that goes wrong and by chance gives the right value |
| kept | Where a step only moves cells, renames or hides, a formula whose precedents kept their values keeps its own | References that do not follow |
| reopened | A workbook saved and opened halfway through the steps goes on as one that was not | What a file does not bring back, met by a later edit |
| hasty | Steps taken while the calculation of the one before still runs end where waiting for each ends | Entries during a calculation |
| iterated | Allowing iteration changes nothing in a workbook without a circle | The iterating calculation |
| grouped | Entries made as one group, as an agent's proposal is, give what they give one by one, and are undone one by one | A group's commit and its undo steps |
| displays | Data bars, charts and validation lists show what they show over the same values typed in | What is drawn from other values than the cells show |

Under manual calculation most comparisons have nothing to say, as a workbook is out of date by right. There `settled`,
`unasked` and `explained` (for what was just entered) judge each step, and a case that ends so is calculated once more at
the end, so that what it has lost track of shows against a workbook built anew.

The rules of `written` are Excel's: a test asks them of every step in Excel's recorded answers
(`excel_keeps_these_rules`; other folders of answers can be named in `WORKBOOK_FUZZ_EXCEL`).

What Excel itself leaves open is not compared: arrays that contend for the same cells, circular references, and
arrays that feed themselves. These are counted as `left_out`. A formula that DNA Calc takes for circular where nothing can
feed itself is a finding of `settled` (`no_circle`).

## How it searches

- **Making.** Nineteen kinds of formula and fifty-six kinds of step (undo and redo among them), with few cells, few sheets and small numbers, so that
  things meet: ranges overlap, spills hit constants, a deleted row holds a precedent. A new case draws from some 30% of the
  kinds of step, so that those it has meet each other. Some columns are 17 to 44 rows long, where lookups keep an index
  and sums share a walk.
- **Aiming.** A step is taken at a cell that a formula reads (a quarter of the time), at the place of the step before (a
  fifth), or anywhere; and now and then a formula is typed again as it was. What takes two steps on the same cells, such as
  a row deleted and then its sheet, comes together seldom when steps are strewn.
- **Manual calculation.** A quarter of the cases run some of their steps under manual calculation, so that values stay
  out of date through many edits.
- **Learning.** Each kind of formula, step or change is an arm. The share of the next cases an arm gets
  follows what it has given for its time, findings and new behaviour, and no arm drops to nothing (`Arms`).
- **Keeping.** A case that shows something new is kept and changed further (`Corpus`). New means a new pair of steps, a new
  outcome of a kind of formula, or with `--cover` a branch of the engine no earlier case reached.
  In one comparison (110 seconds, 2 workers, seed 71) the plain search ran 838 cases and `--cover` 469. Each found 21
  kinds of fault: 20 the same, one only plain (dc-v3ikr.17) and one only with `--cover` (dc-v3ikr.21, new). In the long run of 23 December (dna-firehorse, 2 hours
  each, 4 workers) the plain search ran 50,923 cases and gave 81 lines of findings, `--cover` 32,549 cases and 54
  lines. Replayed on repaired code, each had found a fault the other had not: plain dc-v3ikr.30, `--cover`
  dc-v3ikr.33. So a long run is worth making with both.
- **Starting points.** The engine scenarios with Excel answers are read at the start of every run.
- **Shrinking.** Sheets, cells, steps and parts of formulas are taken away while the same property still fails
  (`Shrinker`). A case that ends the process is shrunk in processes of its own.
- **One fault, one finding.** Shrunk cases with the same property, message, steps and kinds of formula count as one.

## What becomes of a finding

1. The shrunk case goes to `tools/workbook-cases/cases/<name>.json`, and its signature with a bead to `known.tsv`.
   `committed_cases_hold_or_have_a_bead`, in the ordinary check, replays the folder.
2. The repair takes the line out of `known.tsv`. From then on the case is a regression test.
3. If the right answer is Excel's to give, the case goes to `crates/calc-host/tests/fixtures/engine` and Excel reads it.

The folder also has a few crowded workbooks (`holds-*.json`) that keep every property, for the ordinary check.

## Asking Excel

DNA Calc can agree with itself and be wrong. `questions` takes from a run's corpus the few cases that between them
show the most, each a folder with a `scenario.json`. `tools/excel-session/scenario-job.ps1 -Cases <dir>` has Excel
build each workbook, take each step and write down every cell, and `cargo xtask scenario --root <dir>` compares.
Left out are cases with circular references, as what they show depends on the way there, and cases with
undo, which Excel does not keep for the calls of a script.

The first 40 workbooks were answered on 2026-12-23 (build 20625). In the 37 that Excel could build, no value DNA Calc
calculated was wrong, in 65,201 formula readings. What differed was formula text (dc-v3ikr.6, .8, .9), spilled values lost
under manual calculation (dc-v3ikr.17), and edits DNA Calc refuses, after which a workbook is not compared further (28% of
the readings). Sixteen of them are now `fuzz-*` cases of the engine corpus.

Long runs belong on a host with time to spare, never in the ordinary check. What they find arrives as beads.

`cargo xtask planted-faults run` measures the fuzzer itself: it puts repaired faults back, one at a time and in a copy
of the sources, and says which the fuzzer finds, meets without noticing or never meets (tools/planted-faults/README.md).

## Models and proofs

The TLA+ models (dc-c9xia, `docs/research/state-models/`) settle small state machines for every
interleaving; the fuzzer runs the real engine on some. Lean proofs are planned (dc-jb6wd), none exists yet. They meet in two places. A trace TLA+ finds against a
model is written as a case here, to see whether the engine does it too. And the engine's recorded scheduler steps are checked
against the model `Waves` in every case (property `modelled`); `traces` writes them for the TLA+ checker itself. How that was
tested, and what it corrected in the model: `docs/research/state-models/E1-recalculation/README.md`, Recorded runs.

## What this replaced

| Fuzzer or random test | Good for | Now |
|---|---|---|
| `cargo xtask fuzz readers` (dc-pun36) | Broken files: xlsx, xlsb, xls and VBA readers | Moved here: `cargo xtask workbook-fuzz files`. The sweep step `reader-fuzz` runs it as before |
| `d2_review__random_sessions_agree_with_fresh_projections_and_calculations` (`calc-host/tests/round_trip.rs`) | Undo, fresh calculation, saved values, and subscriptions followed; 720 steps on one fixture with ten formulas | Retired: `undo`, `fresh`, `save` and `followed` check the same. Its one kept seed is `cases/manual-entry-keeps-readers.json`, in 7 steps. The named cases beside it stay |
| `random_dag` and `random_ops` in `make-scenarios.py` | Random workbooks with Excel's answers | Generators retired: `questions` makes new ones. The ten cases with their answers stay |
| `dc_dxm__*`, `dc_2m0__*` (`calc-host/tests/incremental.rs`) | Edits to a loaded file with shared formulas, against a fresh open, also on four threads | Stays: a file with shared formulas is something the fuzzer does not write |
| Pages against an ordered map (`calc-doc-model/src/root.rs`) | One data structure | Stays, a unit test |

Before the random session test was retired, the fault it had once found (dc-hpng4, a line of `calc-engine/src/recalc.rs`) was put
back. The old test found it. The fuzzer at first did not, which is why manual calculation and undo now come up as often
as they do; it then found it within 80 seconds on four cores, from both seeds tried. A fuzzer is replaced only after such a trial.
