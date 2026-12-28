# Many states of one workbook: implementation spec

Status: second version, 29 December 2026, after an independent review of the first. Nothing of the prepared model is built.

Code references are to DnaCalc master at `a89afdb12`, as `file` and symbol. Appendix A has the measurements behind this spec. Appendix B says what the review found and what changed.

## 1. What is to be built

The engine gets a **prepared model**: given some input cells and some result cells, it answers "what would the results be if the inputs held these values", many times, without changing the workbook. On it stand slopes, remembered partial results, and later the Solver.

It starts small. The first release takes models whose formulas have fixed, written references and give one value each. Every other model is refused with a reason and goes the ordinary way. Later stages take in more.

| Word | Meaning |
|---|---|
| Input | A cell whose value the caller replaces |
| Result | A cell whose value the caller wants |
| State | One value for every input |
| Trial | Working out the results for one state |
| Step | One formula of the prepared model |
| Affected | A formula whose value may change with an input, by any road |
| Needed | A formula that a result may read, directly or through others |
| Closed | A formula whose reads are all known beforehand, and that asks nothing else about the sheet |
| Snapshot | The settled workbook the model is prepared from. It doesn't change while the model lives |

Out of scope here: the Solver's own methods, its dialog and its VBA functions, and the view. They use the calls of section 8 and nothing beneath them.

## 2. What must hold

A design that breaks one of these rules is wrong, however fast.

1. **Same bits.** A trial gives the bits, type and error that DNA Calc gives when the same values are entered in a copy of the snapshot and it recalculates as after any entry, with the same clock and the same random numbers.
2. **Refuse, don't guess.** A result the trial can't vouch for gives a typed reason that names a cell.
3. **Every calc value.** An input may be a number, a text, a logical, an error or a blank. Values between and results may also be arrays, once stage 3 takes them in. Numbers have a shorter route and no other privilege.
4. **Nothing is touched.** No published result, stamp, pending mark, tick, event or view changes. No macro, add-in function, subscription or asynchronous call runs.
5. **One evaluator, one placement.** Formulas run through CalcFml's compiled plans and CalcFunc's kernels. Arrays are placed by the same code as in a recalculation. The prepared model has no arithmetic and no spill rules of its own.
6. **Only fresh values.** Every fixed value a trial reads was calculated from the present cells. What is out of date, or comes from the file without a calculation, is withheld when a formula really reads it.
7. **The same on any number of threads.** The thread count, the order of the states and what is remembered never change an answer.
8. **Every slope says what it is.** Analytic, measured with an error estimate, or not available with a reason.

## 3. What exists today

| Piece | Where | What it does | What happens to it |
|---|---|---|---|
| Trials | `calc-engine/src/data_table.rs`, `Trials::values` | Answers states for the What-if view through `WhatIf` | Asks the prepared model first, and `WhatIf` where that refuses |
| Substitution | same file, `WhatIf`, `WhatIfReader` | Evaluates affected formulas on demand, with a map from node to value | Stays for data tables and for looking into a formula. In tests a second witness, never the judge |
| Affected formulas | same file, `Affected`, `AffectedSets` | The formulas after a set of inputs | Used, with the additions of section 5.3 |
| Order | `recalc.rs`, `schedule`, `ReadersCache`, `Route` | Dependency order. Can fall back to written references only | Used for closed formulas |
| Number formulas | `calc-fml/src/eval/numbers.rs`, `over_ordinary_numbers` | Runs a formula over single cells with numbers | Used as it is |
| Plain formulas | `calc-fml/src/eval/plain.rs`, `over_plain_values` | The same for texts, logicals and errors. An empty cell isn't allowed there | Used as it is, with the same conditions |
| General evaluator | `calc-fml/src/eval/run.rs`, `evaluate`, with `ReferenceReader` | Everything else | Used, with a new reader |
| Placement | `recalc.rs`, `array_outcome`, `spill_placement`, `collision`, `place_value` | What a cell shows and fills, who gets a cell that two arrays want | Stage 3 makes it callable for a trial |
| Reuse rule | `calc-fml/src/eval/mod.rs`, `CompiledPlan::follows_from_reads` | Whether a result follows only from what the formula reads and the settings | One part of the test in section 6 |
| Goal Seek | `calc-host/src/session.rs`, `goal_seek`; `goal_seek.rs`, `search` | Calculates in full for each trial. The first trial writes nothing | Section 8.3 |
| Responses | `calc-host/src/response.rs` | Rise or fall of one formula when one of its references moves and all other cells stand still | Unchanged. A slope of the whole workbook is another question |

Facts that shape the design:

- **`WhatIf` pulls values**, so a moving `INDIRECT` finds its new target. It pays for that with a map, a scratch space and a search for each formula and state. On a chain of 1,000 it was slower than a recalculation.
- **`WhatIf` is wrong in some workbooks**, as the review showed by running them: arrays that compete for a cell, a cleared cell that was in an array's way, boxed arrays, nested `SUBTOTAL` over a changing spill, a computed read of a data table, and values left out of date in manual calculation. Agreement with it proves nothing by itself.
- **The dependency graph doesn't hold everything a formula can notice.** `COUNTBLANK` and the database functions ask whether rows are in use elsewhere on the sheet. Such a count changes only when the formula is calculated for another reason. Excel does the same: in our trials of 28 December it kept the old count until a full calculation. After a cell in the range was cleared, Excel's count even depended on what the cell had held before.

## 4. Values and inputs

### 4.1 Slots

```rust
/// The values of one state.
struct Slots {
    value: Vec<CalcValue>,
    state: Vec<SlotState>,      // Ready, Invalid, Withheld(reason number)
}
```

The slots hold ordinary `CalcValue`s. The first version kept bare numbers apart from other values. That saves 2 to 4 ns per read, against about 200 ns for a step of the test chain, and it costs a second form of every value. The slots stay private to the module, so a compact form can come later if a profile of whole trials asks for it.

- `Withheld` is a state of the slot and not a worksheet error. `IFERROR` doesn't catch it. Only a step that really reads it becomes withheld too: `=IF(A1,B1,C1)` with a withheld `C1` still answers when `A1` is TRUE.
- `#N/A` is an ordinary value.
- `Invalid` slots can't be read. This matters from section 5.6 on.

### 4.2 When two values are the same

`CalcValue::representation_eq` is the test everywhere: number bits, UTF-16 units of texts, overflow marks, and arrays cell by cell. `==` won't do, because it calls 0 and -0 equal. `representation_eq` ignores the mark `Written`, so that mark is compared beside it, as `same_value_since` does.

### 4.3 Giving a value to an input

All callers go through one function, which does what entering that value does:

| Case | What happens |
|---|---|
| Number | Any finite `f64`, bits kept. With precision as displayed, rounded to the cell's format as `calc-host/src/command.rs`, `as_displayed`, does |
| Text, logical, error | Stored as it is. A text "5" stays a text; each function converts it by its own rules |
| Blank | The cell is empty: `ISBLANK` is TRUE, `COUNT` leaves it out, and it stands in no array's way |
| The input holds a formula | The value replaces the formula. `ISFORMULA` then gives FALSE and `FORMULATEXT` gives `#N/A`, even if the value is the same |
| An array, a function, an image, a number with an overflow mark | Refused. An array is given as one value per cell |
| A cell inside an array, a data table or a pivot table | Refused |

The answer includes the **effective** inputs, since two requested numbers can become the same number. Typed text such as "12%" is entry, and the host turns it into a value beforehand (`interpret_entry`).

"Leave this input as it is" isn't the same as blank, and not the same as giving its present value when it holds a formula. States therefore carry it as a choice of its own.

## 5. The prepared model

### 5.1 What a model may contain

The compiled plan of each formula says what it can do. A list in the module says which of these abilities the prepared model can answer. An ability not on the list means refusal, so a new function or instruction is refused until someone has thought about it.

| A formula in the model that | From stage |
|---|---|
| reads single cells and ranges by written references, names and tables included, and gives one value | 1 |
| uses only the numeric mode, the settings, the clock and its own place | 1 |
| asks for a formula's text or whether a cell holds one, where no input can change the answer | 1 |
| reads what is computed: `INDIRECT`, `OFFSET`, `A1:INDEX(...)`, and `SUMIF` with a short third range | 3 |
| gives an array, or reads a cell that an array in the model might fill | 3 |
| counts blanks or rows in use: `COUNTBLANK`, `DCOUNT` and the like | not planned where an input reaches it; its present value otherwise |
| uses `SUBTOTAL` or `AGGREGATE` | 1 if no input holds a formula and no array changes; else 3 |
| draws random numbers | 3 |
| reads `WEEKNUM`'s week start left by another formula | not planned |
| lies on or behind a circular reference or a data table | not planned |
| calls VBA, an add-in, `RTD`, a cube or an asynchronous function | not planned |

Refusal is **per result and on demand** where it can be. A step with a forbidden ability becomes a withheld slot. A result that never reads it is answered. Only faults of the question itself refuse the whole model.

`COUNTBLANK` over a range that no input reaches keeps its value, as it does after an ordinary entry. One that an input reaches is withheld, because its count depends on the history of the sheet.

### 5.2 Data structures

```rust
pub struct Prepared<'a> {
    snapshot: &'a Snapshot,        // model, engine state, clock, settings, view facts
    id: PreparedId,                // a workspace of another model is refused
    inputs: Box<[Slot]>,
    results: Box<[Slot]>,
    steps: Box<[Step<'a>]>,        // calculation order; each kept formula exactly once
    places: Box<[Place]>,          // places of all steps' references, end to end
    ranges: Box<[RangePlan]>,      // each distinct range once
    readers: Csr<StepId>,          // slot to the steps that may read it
    fixed: FixedRanges,            // section 5.5
}

struct Step<'a> {
    instance: &'a FormulaInstance, // plan and placed areas, as bound today
    numbers: bool,                 // plan().over_numbers(): two flags, both can be false
    plain: bool,                   // plan().over_plain()
    out: Slot,
    places: Range<u32>,            // one per entry of instance.areas()
    reach: InputSet,               // every input it may depend on; `All` when unknown
}

enum Place { Slot(Slot), Range(RangeId), Refused(PlacementError) }

struct RangePlan {
    area: GridArea,
    changed: Box<[(u64, Slot)]>,   // inputs and steps in it, row by row
    stale: Box<[CellKey]>,         // fixed formulas in it without a fresh value
}

pub struct Workspace {
    model: PreparedId,
    state: Vec<Given>,             // the last complete state
    slots: Slots,
    due: BitSet,
    complete: bool,
    frames: FramePool,             // an EvalScratch and evaluation state per nesting level
}
```

A single fixed cell gets a slot. A fixed range gets none. For 100,000 steps the slots take about 5 MB for each open state. A copy of a workspace costs time and memory in proportion to that, so a search with thousands of open branches keeps lists of inputs and not workspaces.

### 5.3 Preparing

```
prepare(snapshot, inputs, results):
  check the question: cells exist, no input twice, no input that 4.3 refuses
  affected = Affected::of(inputs)
  needed   = walk back from the results over all possible reads
  kept     = affected and needed; edges into an input that holds a formula are cut
  for each kept formula: test its abilities; forbidden ones become withheld slots
  order    = dependency order of the kept closed formulas
  check that every kept formula appears in `order` exactly once, after all it reads
  resolve every reference to a place; note fixed formulas without a fresh value
  run the snapshot as it is, with no input replaced, and compare
```

- **Affected and order are different questions.** Affected is generous: every cell an array might fill counts. An order made from such generous edges can show circles that aren't there. So the order uses written references among closed formulas only, and `prepare` checks that it is complete. `schedule` alone doesn't promise that, since it can drop edges.
- **Fresh** means calculated by DNA Calc from the present cells, with nothing pending before it. `FormulaResult::Calculated` isn't enough: in manual calculation a result can be calculated and out of date. The host can calculate a private copy first; otherwise such a cell is withheld when read.
- **The comparison is an alarm and not a proof.** It runs the workbook unchanged, inputs included, and compares every step that ran with its fresh published value. A difference means a fault in our code or a missing ability. The model is refused and the cell reported. It can't see branches that weren't taken.

### 5.4 A full trial

```
run(workspace, state):
  complete = false
  write the effective inputs; all other slots become Invalid
  for step in steps:
      if step.numbers and all it asks for are ordinary numbers: number route
      if no value and step.plain and none it asks for is blank or qualified: plain route
      if no value: evaluate(plan, PreparedReader), with fresh evaluation state
      value = as the cell holds it (publishable, rounded to its format where set)
      write the slot, Ready or Withheld
  workspace.state = state; complete = true
```

- The route is chosen again in each trial, by the values. A price that becomes "n/a" in one state takes another route there and the number route again in the next.
- The short routes ask for values through a callback, and only for those they need. A withheld value is noticed there and not before. A route that gives up leaves nothing behind.
- `PreparedReader` looks up an address in this order: inputs, forbidden cells, steps, fixed values. A read of a forbidden cell is withheld and never falls through to the snapshot's value.
- Floating-point status belongs to one formula's evaluation. Each evaluation therefore has its own frame.

In a closed model this order is sound: when a step runs, everything it can read is ready.

### 5.5 Ranges

| Range | What happens |
|---|---|
| Nothing in it can change, and all of it is fresh | Its sum, its cells or its lookup index is made once and shared (`AreaSum`, `AreaCells`, `LineIndex`). The memory counts against the model's limit |
| Some cells can change | Fixed runs come from the snapshot and changed cells from slots, in row order |

A lookup index that covers only part of a column says so, and a key it doesn't find is then searched in the rest.

**A sum is never updated by subtracting and adding, and no running total is kept.** The first version allowed a running total in extended precision. The review showed that this gives 1 where `SUM` gives 0, because the kernel stores its total as an `f64` after each addition. It can return only when the kernel itself can say where to continue.

### 5.6 Changing a few inputs (stage 2)

Only for models in which every step is closed.

```
change(workspace, some inputs):
  if not complete: refuse; a full state is needed first
  complete = false
  write each input that isn't the same as before; mark its readers due
  while a step is due: take the first in order, and produce(step)
  update workspace.state; complete = true

produce(step):            // the only way a step gets a value
  before = slot
  clear its due mark; evaluate; write the slot
  if the slot isn't the same as `before`: mark its readers due
```

- Everything due before a step in the order has been dealt with when that step runs. So a step compares a settled value with a settled value, and stopping at an equal one is safe.
- "The same" compares the state of the slot, too. A slot that goes from withheld to a number has changed.
- After a stop in the middle the workspace refuses changes until it gets a full state. The last complete state stays known.
- A branch of a search copies the whole workspace, marks included.

### 5.7 Computed references (stage 3)

A model with a computed reference runs in full for each state, with pulling: when a step reads a cell whose step hasn't run in this trial, that step runs first. A read that comes back to a running step is circular and withheld.

- Affected formulas that aren't needed at first are kept, because a reference may move to them. They run only when read.
- Each level of pulling has its own frame and scratch space. Beyond 16 levels the work moves to an explicit stack, as `DEPTH` in `data_table.rs` does. That's allowed because nothing in a model has an effect outside it.
- Every actual read goes through the lookup order of section 5.4, so a computed read of a data table is noticed.

The argument that this finds everything: if no input, selector or observed fact differs from the snapshot, the formula takes the same path and reads the same cells. Otherwise the first difference it meets is among the affected formulas, and pulling finds the new target. That needs an affected set that covers everything a formula can observe. This is why abilities come first in this design.

### 5.8 Arrays (stage 3)

The first version placed arrays with the helpers of `WhatIf`. Five of the review's examples of wrong values come from there. Instead:

- `array_outcome`, `spill_placement` and `collision` are changed to take a view of occupied cells, which either a recalculation or a trial supplies. Boxed arrays, old array formulas and function values then follow the ordinary rules by themselves.
- A trial first builds the occupied cells of its state: a cleared input is free, a filled one is in the way.
- Where two arrays of the model could want the same cell, or an array could read what it fills, the arrays and their readers are withheld. A trial never decides such a contest, because in a recalculation the order of work decides it.
- An array's outcome is the whole of it: the shape, every cell, and blocked or not. A change in any of them counts. The first cell alone says nothing.
- Reading a cell that an array may fill waits until that array has run, also for single cells and for results.
- `SUBTOTAL` and `AGGREGATE` ask which cells hold subtotals in this state, and not in the snapshot.

### 5.9 Random numbers, time and outside data

| Source | In a trial |
|---|---|
| Random functions, "as shown" | The numbers the cell drew last. This is the default from stage 3 |
| Random functions, "run k" | A stream made from the snapshot, the cell, the run and the number of the draw. **All** formulas that draw are then affected, also those no input reaches, and the comparison in `prepare` uses the numbers as shown |
| `NOW`, `TODAY` | The snapshot's clock |
| Links to other workbooks | The snapshot's values. The answer says that it rests on them, as Goal Seek needs to know |
| `CELL`, `INFO`, `GET.CELL` | Withheld in stage 1. Later one fact at a time |
| VBA, add-ins, `RTD`, cubes, asynchronous functions | Withheld when a formula really calls them |

The same run gives a cell the same first draw in every state. A formula that takes another branch may use the second draw where another state used the first.

**User functions never run in a trial.** The first version allowed them if the caller wished. But a function with a counter of its own gives answers that depend on the order of the states, which breaks rule 7. The Solver and Goal Seek take the ordinary road for such workbooks: enter, calculate, read. That's also what an author of such a function expects to see.

### 5.10 Threads and owners

The host owns the snapshot and the job. The snapshot is a copy of the engine state, made once per question, as a save makes it (`EngineState::snapshot_for_save`, `PinnedCalculation`). `EngineState` is `Send` and `Sync`; the table of user functions isn't and stays behind. `Prepared` borrows from the snapshot inside one scope and is shared by the workers. Each has its own workspace, frames and memory for remembered values.

The snapshot carries the model revision, the result generation, the input version and the settings. When a job delivers, the host compares them with the live workbook. An answer from an older edition is marked as such, or dropped.

Workers take blocks of neighbouring states. When the caller says "enough", each worker finishes its state. The answer lists which states are done, by number, because with several workers a mere count doesn't say which.

## 6. Remembering more than the last value (stage 2)

The dependency graph remembers one value per formula: the last. If a group of formulas follows only from some inputs, its outcome can be kept for several values of those inputs.

### 6.1 Which steps

A step may be remembered when its model is closed and its plan's services are among the numeric mode, the settings, the clock and its own place, and **the same holds for every step before it**. A clean formula after an unclean one isn't clean: its known set of inputs may be too small.

Volatility isn't the test. `NOW` within one snapshot is a constant.

### 6.2 Groups by input

All steps with the same `reach` form a group. The key is the values of those inputs. In a table over a row and a column input there are three groups: row only, column only, and both.

```rust
struct Group {
    steps: Box<[StepId]>,
    key: Box<[Slot]>,        // the inputs, at most 8
    exits: Box<[Slot]>,      // slots read outside the group, and results
}
```

- **A hit** writes the exits through the same door as `produce`, so readers hear of changes. All other steps of the group become `Invalid`.
- **A miss** evaluates the whole group. No step in it may stop early against an invalid slot.
- Invalid slots stay so in copies of the workspace, after the memory is full and after remembering is switched off.
- Keys are compared in full. A hash only finds the candidate.
- Only complete groups without withheld values are kept.

Whether it pays is measured: groups that cost less than a few lookups are left out, and a group that rarely hits is switched off. One limit for the question, 64 MB at first, is shared by its workers. These are settings and not part of correctness, and tests force hits and evictions.

### 6.3 What is left out for now

- **Keys by what a single formula reads.** They need proof that the read cells are the same ones. First count how often it would help in real searches.
- **Remembering in ordinary recalculation.** The examples I gave, `XIRR` and `YIELD`, don't even use the short routes. It needs its own evidence and leaves this spec.
- **Data tables** follow as stage 4, with conditions. A table is calculated in the middle of a recalculation, while other work is pending. A model prepared for it belongs to that moment and is dropped when a new dependency appears. A row or column value that itself reads an input cell is worked out while the table cell before still stands (`before` in `data_table.rs`). Such tables, and all others with an ability we don't cover, keep `evaluate_cell`.

## 7. Slopes (stage 5)

### 7.1 What a slope is of

A worksheet function has two behaviours: the smooth function it stands for, and the numbers it really gives, with their rounding, guards and early stops. A slope from a rule describes the first, and a slope by steps the second. For most formulas they agree. For `XIRR` they don't: raising 110 by 0.00000001 moved its result as if the slope were 1.19, where the true one is 0.01.

```rust
pub enum Slope {
    /// No road from the input to the result, in any allowed state.
    None,
    /// The slope of the smooth function, at this point.
    Analytic(f64),
    /// From trials: what the cells really do over this distance.
    Measured { slope: f64, error: f64, step: f64 },
    No(WhyNot),   // jump, kink with two slopes, not a number, at the edge, withheld, too rough
}
```

A road through one measured step makes the whole slope measured.

### 7.2 What kind of model it is

Each slot gets a kind, never better than the kinds it's made from: `Fixed`, `Affine`, `Smooth`, `Bent`, `Jumps`, `Unknown`.

| Operation | At least |
|---|---|
| `+`, `-`, `SUM` over numbers | the worst operand |
| `*` with one fixed operand; `/` by a fixed number that isn't 0 | the worst operand |
| `*` or `/` otherwise; `EXP` and other smooth functions, where the inputs stay inside their domain | `Smooth` |
| `ABS`, `MAX`, `MIN` | `Bent` |
| `IF` with a condition that is the same in every allowed state | the branch taken |
| `IF` otherwise, comparisons, `ROUND`, `INT`, anything through a text or a logical | `Jumps` |
| `INDEX`, lookups | the returned cells only if the key, **the searched column** and the shape are all fixed; else `Jumps` |
| Everything else | `Unknown` |

`=ABS(A1)/2` is `Bent`: a fixed divisor doesn't mend what comes before it. With precision as displayed every number format is a `ROUND`.

Which input reaches which result comes from `reach`, the generous set. `None` is said only if there's no road at all.

### 7.3 Rules and the way back

- **A rule belongs to a call as it really happened**: its arguments with their origin, which were left out, the shape of ranges, and the value the exact kernel gave. It answers for each argument with a slope or a reason. In `=A1^B1` at -2 and 2, the slope for A1 is -4, and there's none for B1.
- **The values come from the ordinary evaluation**, which notes each call on a tape. There's no second interpreter that could drift from the first.
- **At a border there's no slope.** Where `MAX` ties or an `IF` stands on its edge, the answer is a kink or a jump. Adding up the branches that happen to be taken gave 0 in an example where neither side has slope 0.
- **Functions that solve an equation** (`IRR`, `RATE`, `YIELD`) use the slope of the equation at the solution, if the residual is small and the root is a simple one. `XIRR` stops early and is labelled.
- **The first rules** are the operators, `SUM`, `SUMPRODUCT`, `EXP`, `LN`, `SQRT` and `NORM.S.DIST`. More follow by need, not by number.

Backward, one pass gives the slopes of one result for all inputs. It goes through the tape of this trial, each reader before what it read. A formula that reads a cell twice gives credit twice. A remembered group has no tape, so it's calculated again for slopes. A value that didn't change can still have another slope: `=A1*A1` at -1 and at 1.

One pass serves several inputs only if no result depends on two of them. For several results the same holds the other way round.

### 7.4 By steps

Whole trials, one input at a time, on both sides:

- The caller gives a scale for each input, so that there's a sensible step at 0. The first step is the cube root of 2⁻⁵² times the larger of the scale and the input's size.
- The distance is taken from the effective inputs. If rounding swallows the step, a larger one is tried. At a limit, both points lie on the inner side.
- **The left and the right slope are compared**, and two step sizes. `ABS` at 0 looks flat to a two-sided step of any size; only its sides disagree. If they disagree beyond the expected error, the answer is `No`.
- `ROUND` can look flat between two jumps. So the kind from section 7.2 is always given beside a measured slope.

### 7.5 Linear models

`Affine` describes the formulas and not the bits. The review gives an example with 1E16 in which the sheet allows x = 2, while its ideal linear form allows only 0. A check of the final answer can't notice a better answer that was never tried.

So the Solver may use the simplex method on an `Affine` model, and Excel's does the same kind of thing. It then checks the constraints in the sheet itself and reports the objective the sheet gives. It says "optimal for the linear form of the model" and doesn't claim more.

## 8. The calls

### 8.1 Rust

```rust
pub struct Ask<'q> {
    pub inputs: &'q [CellKey],
    pub results: &'q [CellKey],
    pub draws: Draws,              // AsShown or Run(u64); stage 3
    pub memory: usize,             // for shared ranges and remembering, all workers together
}

/// One input of a state.
pub enum Given { AsIs, Value(CalcValue) }      // Value(blank) clears the cell

/// One result: a worksheet value, or why there is none.
pub type Answer = Result<CalcValue, Withheld>;

impl<'a> Prepared<'a> {
    pub fn new(snapshot: &'a Snapshot, ask: &Ask) -> Result<Self, PrepareRefusal>;
    pub fn coverage(&self) -> &[Coverage];     // per result: answered, or which ability is missing
    pub fn workspace(&self) -> Workspace;

    pub fn values(&self, at: &mut Workspace, state: &[Given], out: &mut [Answer]) -> Result<(), Fault>;
    pub fn change(&self, at: &mut Workspace, to: &[(usize, Given)], out: &mut [Answer]) -> Result<(), Fault>;
    pub fn effective(&self, at: &Workspace) -> &[Given];

    /// Many states on several threads. States are given as differences from a common one.
    pub fn many(&self, states: &States, threads: usize, enough: &(dyn Fn() -> bool + Sync)) -> Answers;

    pub fn structure(&self) -> &Structure;
    pub fn slopes(&self, at: &mut Workspace, scales: &[f64], out: &mut SlopeTable) -> Result<(), Fault>;
    pub fn gradient(&self, at: &mut Workspace, weights: &[f64], scales: &[f64], out: &mut [Slope]) -> Result<(), Fault>;
}

pub enum Withheld {
    OutOfDate(CellKey), Circular(CellKey), DataTable(CellKey), OutsideCode(CellKey),
    OutsideData(CellKey), Contested(CellKey), Unsupported(CellKey, Ability), NotModeled(CellKey, NotModeled),
}
/// Faults of the call and not of the model.
pub enum Fault { WrongModel, WrongLength, BadIndex, NotComplete, BadInput(usize, WhyNot), Stopped }
```

A convenience for solvers takes and gives `f64`. If a result isn't an ordinary number, it says which and why. It never uses NaN as a sign.

`slopes` and `gradient` work at the state the workspace holds and leave it unchanged. `gradient` gives the slopes of the weighted sum of the results.

### 8.2 Use cases

**A choice between texts.** The input is a scenario name, and the results are a price and a verdict.

```rust
for name in ["Low", "Base", "High"] {
    model.values(&mut at, &[Given::Value(CalcValue::text(name.into()))], &mut out)?;
    // out[0] = 118.4, out[1] = "OK"; for a name the lookup doesn't know, both are #N/A
}
```

**A sensitivity picture** of 40 inputs and 3 results: `many`, with each state given as one difference from the present one. From stage 2 each costs only what follows that input.

**A linear model.** `structure()` says `Affine` for the objective and all constraints. `slopes` at one point gives the matrix, and `values` there gives the constants. The simplex method runs without the workbook. Section 7.5 says what may be claimed.

**GRG.** At each point `slopes`, or `gradient` with multipliers as weights; then trials along the search line. An error or a withheld answer is a wall: the step is halved. At a kink the measured slopes of either side can serve, if the caller asks.

**Whole numbers.** A branch is a list of `(input, value)`. A worker applies the difference between its last branch and the next with `change`.

**Evolutionary search.** `many` over a population, children placed next to a parent they resemble.

**Simulation** (stage 3). Runs 1, 2, 3 for each case with the same numbers, so that cases differ by their inputs and not by luck.

**Any workbook at all.** `coverage()` says beforehand which results have answers. For the others the caller uses the ordinary road.

### 8.3 Goal Seek

Goal Seek moves onto the prepared model only when these points are kept, each with a test:

- The first evaluation is the workbook as it stands. An empty changing cell stays empty then: `Given::AsIs`, not 0. With `=IF(ISBLANK(A1),1,A1)` and goal 1, nothing is ever written.
- The last value tried stays in the cell, also after failure, as one undo step with today's events.
- A result that isn't a number ends the search as today. A withheld one restarts today's search from the untouched workbook.
- Targets that depend on random functions, user functions or links keep today's road.
- The final value is entered and calculated in the ordinary way, and that result decides success.

### 8.4 C library and view

The C calls come after stage 2, in `calc-hosting-ffi/include/dnacalc.h`: prepare, values, change, coverage, free. Their details are settled then, with the review's list in hand: lengths, order of states, ownership of buffers, addresses, versions of the settings. `dna_value` has no place for overflow marks or images, so those come back as a reason. The model keeps a mark of its workbook and answers "out of date" after an edit.

`WorkbookQuery::Trials` (contract 1.118) stays. Its states name only the inputs they change, which is `Given::AsIs` for the rest.

## 9. Changes to the present code

| File | Change | Stage |
|---|---|---|
| `calc-engine/src/prepared/` (new) | `ability`, `build`, `run`, `reader`, `input`; then `change`, `remember`; then `slopes` | 1, 2, 5 |
| `calc-fml/src/eval/mod.rs` | `CompiledPlan::abilities()`: everything a plan may observe or do, from its instructions and the declared services | 1 |
| `calc-catalogue/src/declarations.rs` | A declaration for functions that observe occupied rows, formula text or format, and for those that read beyond their written ranges | 1 |
| `calc-fml/src/eval/numbers.rs`, `plain.rs` | Used as they are. Their callback asks by address; a variant that takes places only if a profile asks for it | 1 |
| `calc-engine/src/recalc.rs` | Order over a given set of formulas, with a report of dropped edges | 1 |
| `calc-host/src/command.rs`, `trials.rs` | One function for the effective value of an input | 1 |
| `calc-engine/src/recalc.rs`, `spill.rs` | Placement over a supplied view of occupied cells | 3 |
| `calc-engine/src/data_table.rs` | Tables ask the prepared model where they can | 4 |
| `calc-func/src/slopes.rs` (new) | The rules | 5 |

The prepared model builds its own block: the order with a place for each input. The engine speed work measured that such places would save an ordinary recalculation only 2 to 5%, so it doesn't make one. If ordinary recalculation later lets a run of formulas share one proof, it's to use this block and not a second one.

The faults the review found in the present engine are repaired separately. The prepared model's tests take the repaired engine as judge.

## 10. Tests and stages

**The judge** is a copy of the workbook: enter the values, let it recalculate, read. For each admitted model the test compares bits, types, errors and array shapes. `WhatIf` and a full calculation run beside it. Every difference among the three is explained: only counts of rows in use may differ between the recalculation and the full calculation.

**Each test reports four numbers**: cells asked, matched, different, refused, with refusals by ability. A refusal never counts as a match.

- **The review's examples.** All 25 become fixtures, each with the states in the order given, and back again.
- **Types.** One input goes through blank, empty text, FALSE, 0, -0, a subnormal, "5", "North", "north", `#N/A` and a number, in every order of two.
- **Change against full** after each step of a random series, with a stop in the middle.
- **Remembering** with forced hits, forced evictions, colliding hashes and no memory at all.
- **Threads** 1, 2 and 8, with states in shuffled order.
- **Nothing touched.** The workbook's results, pending work, tick and events are the same afterwards, and no user function was called.
- **Slopes** against 100-digit arithmetic for the smooth function, and against trials for the cells, separately. Kinks, ties and double roots included.
- **The workbook fuzzer** gets the comparison with the judge.

| Stage | Contents | Done when |
|---|---|---|
| 1 | Closed models, full trials, one thread. `Trials` asks it first | No difference on all fixtures and the real Solver workbooks. Coverage is published. Target: 20 times faster than edit and recalculate in the median real set-up, copying and preparing reported apart |
| 2 | `change`, threads, shared fixed ranges, groups by input. Then Goal Seek | Same, plus the 40 by 40 table model with 40 runs of its long chain instead of 1,600 |
| 3 | Computed references, then arrays, then random numbers. One at a time, in the order the refusals of stage 1 suggest | Same, each on its own |
| 4 | Data tables | All data table tests. No table slower beyond the noise of a named set |
| 5 | Kinds, slopes by steps, then the first rules and the backward pass | Section 7's tests. All slopes of one result in the time of about 2 trials, where every step has a rule |
| 6 | C calls, then the Solver | Its own spec |

If stage 1 answers too few of the real set-ups, stage 3 comes before stage 2.

## 11. Still open

1. **How many real models does stage 1 answer?** By the functions they call, nearly all: in 99 of 102 real Solver set-ups in 54 files, the formulas behind the objective use only what stage 1 allows. The other three have a computed reference and a function we don't know. Constraints, arrays and out of date values aren't in that count. So `abilities()` over these files is the first thing to build, before the evaluator.
2. **What does copying the snapshot cost** for a large workbook, and is it worth keeping one between questions?
3. **What does Excel do** in some of these cases? The list of trials is in the project files.

## Appendix A. What was measured

On 28 December 2026, with an unpublished trial version on an Intel server at 2.1 GHz, one thread, numbers only. Every value had the same bits as an ordinary recalculation.

| Case | Edit and recalculate | `WhatIf` | Prepared, trial version |
|---|---|---|---|
| Real Solver set-ups, constraints included, 51 set-ups in 16 files, median | 65 µs | 4.75 µs | 1.3 µs |
| Chain of 1,000 formulas | 1.5 ms | 2.8 ms | 0.2 ms |
| Option book, 3,001 formulas | 6.9 ms | 5.1 ms | 2.7 ms |

- 50 times is the quotient of the two medians. The 51 set-ups aren't independent, since many share a file.
- In the chain's ordinary edit 9% of the time is arithmetic. The rest is accepting the edit (16%), publishing (15%), recording reads (14%), stamps (19%), fetching values (12%), choosing what to run (9%) and setting up (6%). The dependency graph isn't rebuilt.
- All 3,002 slopes of one result, by one backward pass, cost about 1.1 trials.
- A data table of 40 by 40 over a chain of 300 takes 509 ms. A row of 40 takes 17.2 ms.
- A read and a write of a number took 3 to 5 ns as `CalcValue` and 1 ns as `f64`.

## Appendix B. What the review changed

The review was done by GPT-6.3 Astra on 28 December 2026, on the first version. Its verdict was not to build stage 1 as specified. I ran its examples again and agree with that verdict.

| Finding | Subject | What was done |
|---|---|---|
| F1 | `COUNTBLANK` and `DCOUNT` notice rows outside their ranges | Abilities, 5.1. Not a fault: Excel also keeps the old count until a full calculation. The judge is therefore the ordinary recalculation, where the review proposed the full one |
| F2 to F6 | Arrays: contests, cleared cells, boxed arrays, subtotals, inner cells that change | 5.8: ordinary placement or refusal. Not in stage 1. Faults in `WhatIf` passed on |
| F7 | Out of date values behind a branch | Rule 6, 5.3 |
| F8 | Random runs reach formulas no input reaches | 5.9 |
| F9 | User functions and the order of states | Never called, 5.9 |
| F10 | Goal Seek's first trial | 8.3 |
| F11 | Lookups with a fixed key and a changing column | 7.2 |
| F12, F13 | Order of the backward pass, borders | 7.3 |
| F14 | A response isn't a slope of the workbook | Section 3: stays as it is |
| F15 | Running totals | Removed, 5.5 |
| F16 | Computed reads of a data table | Lookup order, 5.4 |
| F17 | Affected and order are two questions | 5.3 |
| F18, F19 | Who marks readers, skipped steps | One `produce`, `Invalid` slots, 5.6 and 6.2 |
| F20 | A clean formula after an unclean one | 6.1 |
| F21 | The comparison at the start | Workbook unchanged, an alarm only, 5.3 |
| F22 | Precision as displayed on inputs | One function, effective inputs, 4.3 |
| F23 | Blank values on the plain route | 5.4 |
| F24 | A stop in the middle; which states are done | 5.6, 5.10 |
| F25 | Memory, and two forms of a value | `CalcValue` slots, 4.1 |

**Where I didn't follow it.** It would ask for each result by pulling and use a fixed order only where that's proved. For closed models both are the same calculation, and the order is what made the trial version fast, so the order stays there. It would also leave out the target of 20 times as a condition. It's kept as a target, and correctness is the condition.
