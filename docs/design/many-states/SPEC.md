# Many states of one workbook: implementation spec

Status: draft for independent review, 28 December 2026. Nothing in sections 4 to 9 is built, except where a row says so.

Code references are to DnaCalc master at `a89afdb12`, as `file` and symbol. Appendix A has the measurements behind this spec.

## 1. What is to be built

The engine gets a **prepared model**: given some input cells and some result cells, it answers "what would the results be if the inputs held these values", many times, without changing the workbook. On it stand slopes, remembered partial results, and later the Solver.

Words used throughout:

| Word | Meaning |
|---|---|
| Input | A cell whose value the caller replaces |
| Result | A cell whose value the caller wants |
| State | One value for every input |
| Trial | Working out the results for one state |
| Step | One formula of the prepared model |
| Affected | A formula that reads an input, directly or through others |
| Needed | A formula that a result reads, directly or through others |
| Base | The values the workbook holds when the model is prepared |

Out of scope here: the Solver's own methods, its dialog and its VBA functions, and the view. They use the calls of section 8 and nothing beneath them.

## 2. What must hold

These rules decide every question below. A design that breaks one is wrong, however fast.

1. **Same bits.** A trial gives for each result the bits, type and error that an ordinary recalculation gives after the same values are entered. A cell the trial can't answer gives a reason, never a guess. Random numbers and the clock stand still, by the rules of section 5.8.
2. **Every calc value.** An input, a result and everything between may be a number, a text, a logical, an error, an empty cell or an array. Numbers have a shorter route. They have no other privilege.
3. **Nothing is touched.** No published result, stamp, pending mark, tick, event, macro or view changes.
4. **One evaluator.** Formulas run through CalcFml's compiled plans and CalcFunc's kernels. The prepared model adds no arithmetic.
5. **One version of the workbook.** A prepared model belongs to one model edition and one published generation. After either changes it answers "prepare again".
6. **The same on any number of threads.** The thread count, the order of the states and what is remembered never change an answer.
7. **Every slope says what it is.** Exact, by steps with an error estimate, or not available with a reason.
8. **The ordinary route stays.** Whatever the prepared model refuses can still be done by entering values and recalculating.

## 3. What exists today

| Piece | Where | What it does | What happens to it |
|---|---|---|---|
| Trials | `calc-engine/src/data_table.rs`, `Trials::values` | Answers states for the What-if view through `WhatIf`. All value types, arrays and `INDIRECT` work | Keeps its meaning. Becomes a thin caller of the prepared model |
| Substitution | same file, `WhatIf`, `WhatIfReader` | Evaluates affected formulas on demand, each once per state, with a map from node to value | Stays as the reference that tests compare with, and for data tables until stage 3 |
| Affected formulas | same file, `Affected`, `AffectedSets` | The formulas after a set of inputs, found once per set | Used as it is |
| Order of calculation | `recalc.rs`, `schedule`, `ReadersCache`, `Route` | Dependency order, kept for the last 16 sets of changed cells | Used. The engine speed work extends it with places for inputs |
| Number formulas | `calc-fml/src/eval/numbers.rs`, `FormulaInstance::over_ordinary_numbers` | Runs a formula over single cells that hold numbers | Used, with a variant that takes places instead of addresses |
| Plain value formulas | `calc-fml/src/eval/plain.rs`, `FormulaInstance::over_plain_values` | The same for texts, logicals, errors and dates | Used, with the same variant |
| General evaluator | `calc-fml/src/eval/run.rs`, `evaluate`, with `ReferenceReader` | Everything else | Used as it is, with a new reader |
| Reuse rule | `calc-fml/src/eval/mod.rs`, `CompiledPlan::follows_from_reads` | Whether a result follows only from what the formula reads and the settings | Used for remembering. Extended in section 6 |
| Unchanged results | `recalc.rs`, `unchanged`, `same_value_since` | An ordinary recalculation keeps a result whose inputs came out the same | The idea is reused inside a trial |
| Goal Seek | `calc-host/src/session.rs`, `goal_seek`; `goal_seek.rs`, `search` | Writes each trial value and recalculates everything | `search` stays. Its trials go through the prepared model |
| Responses | `calc-host/src/response.rs` | Rise or fall of one formula for one cell, by a step of 1/10,000 | Becomes a question to the slopes |

Three facts about the present code matter most:

- **`WhatIf` already gets the hard cases right.** It pulls values: a formula asks for a cell, and the cell's formula runs then. So an `INDIRECT` that points somewhere else in this state still finds the right value. The prepared model must keep that property while running in a fixed order.
- **`WhatIf` pays for it per formula and state.** It allocates a map and a scratch space, searches the affected cells for each read, and starts with nothing for each state. On a chain of 1,000 it was slower than an ordinary recalculation.
- **Lookups and sums over fixed ranges are not shared between states.** `WhatIfReader` doesn't pass on `search_line`, `shared_sum` or `shared_cells`, so each trial reads such a range again.

## 4. Values and slots

### 4.1 Where each type can stand

| Value | As an input | Between | As a result | For slopes |
|---|---|---|---|---|
| Number, also dates | yes | yes | yes | yes |
| Text, logical | yes | yes | yes | no slope, with a reason |
| Error | yes | yes | yes, as a value | no slope, with a reason |
| Empty | yes, the cell reads as blank | yes | a formula never gives it; an input asked for as a result does | no slope |
| Array that spills | no: the caller gives one value per cell | yes | each filled cell can be a result | by steps, per cell |
| Function value (`LAMBDA`) | no | inside a formula only; a cell shows `#CALC!` | as `#CALC!` | no slope |
| Image, cube value | no | carried as it is | as it is | no slope |

An error is an answer, not a failure. `#N/A` in a result is what the workbook would show. A failure is a reason (`Withheld`, section 8) and has no worksheet value.

### 4.2 Representation

A `CalcValue` takes 48 bytes, and a text in it is counted by reference. Reading and writing a number as a `CalcValue` took 3 to 5 ns in a small test here, against 1 ns as an `f64`. So slots keep numbers bare and everything else beside them:

```rust
/// What a slot holds. One byte per slot.
#[repr(u8)]
enum Kind { Number, Blank, False, True, Error, Aside, Withheld }

/// The values of one state. One per thread and per open branch of a search.
struct Slots {
    kind: Vec<Kind>,
    /// The number; an error's code; or a place in `aside` or `reasons`.
    word: Vec<u64>,
    /// Texts, qualified numbers, images and cube values.
    aside: Vec<CalcValue>,
    reasons: Vec<Withheld>,
    /// The cells an array step fills, by the step's fill number.
    fills: Vec<Option<Spill>>,
}
```

- `Number` means an ordinary number with no metadata (`CalcValue::is_plain`). A number qualified as Excel's overflow (`CalcValue::is_excel_overflow`) goes to `aside`, so it is never taken for a plain one.
- The bits of a number are kept exactly, with negative zero and subnormal numbers.
- A slot that once held a text keeps its place in `aside` for the next text. Memory then stops growing after the first few states.
- `Withheld` is a value of the slot, not an abort. Only a step that really reads it becomes withheld too. `=IF(A1,B1,C1)` with a withheld `C1` still answers when `A1` is TRUE.

### 4.3 When two values are the same

Three places compare values: the cut-off inside a trial, the key of a remembered result, and the tests. All use one function, `identical(a, b)`:

- the same type, and for numbers the same bits, so 0 and -0 differ
- texts equal by their UTF-16 units, so "North" and "north" differ, although Excel's `=` calls them equal
- the same metadata: an overflow number is not a plain number with the same bits
- a blank is identical only to a blank, never to 0 or an empty text

`PartialEq` of `CalcValue` is not enough. It compares two ordinary numbers as `f64`, so it calls 0 and -0 equal (tried).

### 4.4 What the types mean for a model

- **Conversion is the function's business.** A text "5" in arithmetic becomes 5 inside the kernel, by the region's rules. No slot is converted beforehand.
- **A blank input is blank.** `=A1=""` is TRUE and `COUNT` leaves it out. A caller that means 0 gives 0.
- **An entered text and a text value are different things.** The caller gives values. Turning "12%" as typed into a number is entry (`interpret_entry`), done by the host before it asks.
- **Precision as displayed.** With that setting, each number is rounded to its cell's format after its step, as `Trials::rounded` does now. An input is not rounded: the ordinary route rounds it at entry, and the host does that before it asks.

## 5. The prepared model

### 5.1 Data structures

```rust
/// Borrowed from one engine state and one model. Can be shared by threads.
pub struct Prepared<'a> {
    state: &'a EngineState,
    inputs_root: &'a ModelRoot,
    stamp: PreparedStamp,          // edition, generation, clock, run
    inputs: Box<[Place]>,          // in the caller's order
    results: Box<[ResultPlace]>,   // a slot, or a cell of a step's fill
    steps: Box<[Step<'a>]>,        // in calculation order
    places: Box<[Place]>,          // the places of all steps' references, end to end
    ranges: Box<[RangePlan]>,      // each distinct range once
    readers: Csr<StepId>,          // slot to the steps that read it
    base: Slots,                   // the values at preparation
    fixed_lines: FixedLines,       // section 5.6
    reuse: ReusePlan,              // section 6
}

struct Step<'a> {
    instance: &'a FormulaInstance, // plan and placed areas, as bound today
    role: ArrayRole,
    route: RouteKind,              // Numbers, Plain, General
    out: Slot,
    fill: Option<FillId>,          // an array formula that fills cells
    places: Range<u32>,            // one per entry of instance.areas()
    /// Its reads aren't known before it runs: INDIRECT, OFFSET, a joined reference, A1#.
    reads_as_it_runs: bool,
    /// Affected but not needed. Runs only when a step reads it.
    spare: bool,
    reach: InputSet,               // which inputs it depends on
    cost: u32,                     // nanoseconds, measured in the first run
}

enum Place { Slot(Slot), Range(RangeId), None /* #REF! */ }

/// A range that a formula reads and that holds at least one affected cell.
struct RangePlan {
    area: GridArea,
    /// Inputs and affected cells in it, by their position row by row.
    changed: Box<[(u64, Slot)]>,
    /// Array steps that may fill blank cells of it.
    may_fill: Box<[StepId]>,
}
```

A workspace holds what one thread writes: a `Slots`, a mark per step for "done in this trial", a set of due steps, and an `EvalScratch` that is reused.

Memory for a model with S slots and R references is about 9 S bytes for each state held, and about 60 bytes per step plus 8 R once. A model of 100,000 formulas takes under 1 MB per state.

### 5.2 Preparing

```
prepare(inputs, results, settings):
  refuse if the state and the model aren't of the same revision
  refuse an input that is given twice, or that lies in an array or a data table
  affected = Affected::of(inputs)                       // exists
  (order, cycles) = schedule(readers of the inputs)     // exists, no sweeps
  needed = walk back from the results over what each affected formula reads,
           and over the array formulas that may fill a cell it reads
  if a needed formula has reads that aren't known before it runs:
      keep every affected formula; mark those outside `needed` as spare
  for each kept formula, in `order`:
      give it a slot, choose its route, resolve each reference to a place
  mark what lies on or behind a cycle or a data table as withheld
  build readers and reach
  run once with the present values; keep the slots as `base`, note each step's cost
  compare each step's value with the published one
```

An input may hold a formula. Its value then takes the formula's place, and the formula isn't a step.

The last line of the listing is a check worth its price of one trial. For every step whose published result is `FormulaResult::Calculated` and current, `identical` must hold. A difference means that something outside the model takes part. Preparation then refuses and names the cell. Results that come from the file (`FileCached`) are not compared, because another version of Excel may have made them.

A single cell that is fixed gets a slot with its value. A fixed range gets no slots, so a sum over a column of 100,000 constants costs no memory. A fixed cell without a value becomes a withheld slot with that reason.

The route is the narrowest the plan allows: `Numbers` if `CompiledPlan::over_numbers`, else `Plain` if `CompiledPlan::over_plain`, else `General`. The engine conditions that `over_single_cells` in `recalc.rs` tests for all formulas (no pivot results, no Lotus evaluation, no iteration) are tested once here.

### 5.3 Running a full trial

```
run(workspace, state):
  trial += 1
  write the inputs into their slots
  for step in steps, except spare ones:
      if done[step] != trial: run_step(step)

run_step(step):
  mark step as running
  if route is Numbers and every slot it reads is Number: value = numbers route
  if no value and route isn't General and every slot read is plain: value = plain route
  if no value: value = evaluate(plan, PreparedReader)
  value = as a cell holds it (publishable, rounded, spilled or blocked)
  write value; done[step] = trial
```

- **The three routes are chosen at each run, by the values.** A price that turns into "n/a" in one state takes the plain route in that state and the number route again in the next. The model isn't prepared again.
- **Each route may give up.** Both short routes already answer `None` when something out of the ordinary comes up, and the evaluator then does the whole formula. So a wrong guess costs time and no correctness.
- **What a cell holds** is decided by the functions that decide it now: `NotModeled::publishable`, the rounding hook and `WhatIf::placed`, which moves into a shared helper.

The order is right for every reference that is written in a formula. It can be wrong for one that is computed. That is what the next rule is for.

### 5.4 References that are computed

`PreparedReader` implements `ReferenceReader`. When a formula reads a cell or a range:

1. If the area is one of the step's own ranges, its `RangePlan` says which cells changed. No search is needed.
2. Otherwise the reference was computed. The affected cells in it are found by binary search, as `WhatIf::changed_in` does.
3. For each affected cell: if its step is done in this trial, its slot is read. If not, **the step runs now**, and its value is read. If it is running already, the read is circular and the reader is withheld with that reason.
4. Every other cell is read from the base, through `WorkbookReader`.

Rule 3 is today's pull rule, used only when the order didn't already do the work. It needs today's guard against deep recursion too (`DEPTH` in `data_table.rs`): beyond 16 levels the evaluation stops, the deepest step runs on its own, and the reader runs again. That is allowed because a step has no effect but its value.

Is the affected set complete when a target moves? Yes. A formula with a computed reference depends on the cells that compute it, by written references, and on what it read last, by `FormulaNode::dynamic_prerequisites`. If neither is affected, the formula computes the same address and reads the same values. If one is, the formula is a step, and rule 3 finds its new target.

### 5.5 Arrays that spill

An array step writes its anchor to a slot and the filled cells to `fills`. The cells it could fill are known only as "blank cells below and to the right", so a range that meets that reach lists the step in `may_fill`.

- A reader of such a range first makes sure that the step has run, then takes values from the fill where the cell is blank and no input.
- A single blank cell that an affected array may fill is treated as a range of one cell, not as a fixed slot. The same holds for a result cell.
- A cell that the base fill covered and this state's fill doesn't is blank, as `WhatIf::filled_in` does now.
- Whether something stands in the way is worked out for each state (`WhatIf::blocks`). `#SPILL!` can come and go between states.
- An array that reads what it fills keeps today's treatment.

### 5.6 Ranges

Most real models end in sums, so ranges decide the speed after single cells do.

| Range | What happens |
|---|---|
| No affected cell in it | Its sum, its cells or its lookup index is made once and shared by all states and threads (`FixedLines`, with the types of `lines.rs`: `AreaSum`, `AreaCells`, `LineIndex`) |
| Some affected cells | The reader gives fixed runs from the base and changed cells from slots, in row order |
| Only affected cells, all numbers | `SUM` and `SUMPRODUCT` read the slots directly, with the kernel's own addition |

**A sum is never updated by subtracting the old value and adding the new one.** The order of the additions decides the last bits. What may be kept is the running total up to the first changed cell, in the kernel's own extended precision. That is an option for later, after measuring.

`FixedLines` differs from `Lines` in one way: `Lines` belongs to one recalculation and is behind locks. The fixed one is filled during preparation and the first run and then only read.

### 5.7 Changing a few inputs

A search changes few inputs between trials. Then most steps keep their values:

```
change(workspace, changed inputs):
  for each input whose new value isn't identical: write it; mark its readers due
  mark every step whose reads aren't known before it runs as due
  while a step is due: take the first in order
      if its value isn't identical to the one it had: mark its readers due
```

- Due steps are bits in 64-bit words, so finding the next one is a scan and needs no queue.
- The stop at an identical value is what makes `MAX`, `IF` and lookups cheap when they absorb a change.
- A spare step that is due doesn't run, so it can't stop the change. It marks its own readers due at once, and runs only when a step reads it.
- An array step whose fill changes shape marks all steps that list it in `may_fill`.
- The workspace must hold a complete state. After a stop halfway it is marked broken, and the next run is a full one.

A branch of a search keeps its own `Slots`. Going back is swapping the slots, not undoing.

### 5.8 Random numbers, time and outside data

| Source | In a trial |
|---|---|
| `RAND`, `RANDBETWEEN`, `RANDARRAY` | By default the numbers the cell drew last (`random::drawn_for`), so the base state gives what the sheet shows. With a run number, fresh ones from `RandomStream`, with the run mixed into the seed. The same run gives the same draws in every state |
| `NOW`, `TODAY` | The clock of the last calculation, for the whole life of the model |
| Links to other workbooks | The values the workbook holds |
| `RTD`, cube functions, asynchronous functions | The value they last gave if their arguments don't change. Otherwise withheld |
| VBA and add-in functions | Withheld unless the caller allows them. Then they run on the owner's thread, once per evaluation, in the order of the steps |
| `CELL`, `INFO`, `GET.CELL` | Facts of the base. A cell's contents through them are ordinary reads |
| `WEEKNUM`'s week start, which one formula can leave for another | As `WhatIf` treats it today. To be settled with a test before stage 1 ends |

Excel's Solver recalculates the sheet, so a user's functions run in it. To match that, calls to them must be allowed in the Solver. They then set the pace, and only one thread runs.

### 5.9 Threads, stopping and the browser

`Prepared` is only read, so threads share it. Each has its own workspace. States are handed out in blocks of neighbours, so that each thread gains from section 5.7. An answer goes to the place of its state and never depends on who made it.

The caller's `enough` function is asked between states. What is done stays valid. In the browser there is one thread, and the host calls with small blocks.

For work that goes on while the person edits, the host holds a copy of the engine state, as a save does (`EngineState::snapshot_for_save`, `PinnedCalculation`). That copies the graph and the results index, once per question and not per trial. `EngineState` is `Send` and `Sync`, so the copy can go to another thread. A user function can't go with it.
## 6. Remembering more than the last value

### 6.1 The idea

The dependency graph remembers one value per formula: the last. Function declarations say more. If a group of formulas follows only from some values, then its outcome can be kept for several sets of those values and given back at once.

### 6.2 Which formulas may be remembered

`CompiledPlan::follows_from_reads` answers this today for ordinary recalculation. It is stricter than a trial needs, because it refuses everything volatile. Volatility is Excel's rule for when to recalculate, not a statement about what the result depends on. Within one prepared model the clock, the settings, the base and the random run stand still. So the rule here goes by the declared services (`ContextFacility`):

| The plan uses | Remember? |
|---|---|
| Only `NumericMode`, `Environment` (its clock stands still here), `NumberSeparators`, `LotusEvaluation`, `ExcelVersion`, `WeekReset` | Yes |
| `Cells` | Yes, if every cell it reads is in the key or fixed |
| `Host`, for the formula's own place (`ROW`, `MATCH` and the others listed in `follows_from_reads`) | Yes: the step is in the key's group |
| `Random` | Yes within one run number |
| `ReferenceText`, or any computed reference | Not in the first version. The cells it reads can differ between states |
| `Callables`: a `LAMBDA`, or a function handed to `MAP` and the like | Not in the first version, though nothing in principle forbids it |
| `WeekState` | No |
| User functions | Only where the author says that the function is repeatable |

The declarations are upper bounds, checked in debug builds for what a kernel asks (`calc-func/src/declared.rs`). So a function that uses a service it didn't declare is found by tests and doesn't become a wrong answer silently.

User functions need a new statement, `UserFunction::repeatable()`, false by default. Skipped calls are visible to their author through counters and logs, so silence must mean no.

### 6.3 What is kept together

A key with 50 numbers for a formula that costs 1.5 µs would lose time. Two groupings pay:

1. **By inputs.** Every step has its set of inputs, `reach`. All steps with the same set form a group. Their values follow from those inputs alone, because whatever they read is fixed or depends on a part of the same set. The key is the values of those inputs, and what is kept is the slots of the group that others read. In a table over a row and a column input there are three groups: row only, column only, and both.
2. **By reads, for one heavy step.** The key is the values of the slots it reads. This hits even when different inputs lead to the same values in between, as after a `MAX` or a lookup.

Both keys hold whole values, compared with `identical`. A hash only finds the candidate.

A later grouping would look for narrow places in the chain: many formulas that reach the rest through one or two cells. I leave it out until measurements ask for it.

### 6.4 When it is worth it

```rust
struct Group {
    steps: Box<[StepId]>,
    key: Box<[Slot]>,        // at most 8
    exits: Box<[Slot]>,      // the slots kept
    cost: u32,               // sum of the steps' measured costs
}
```

- A group is considered when it has at most 8 key values and its cost is at least 8 times that of a lookup. A lookup by two numbers took 18 to 30 ns in a small test, so a group from about 0.5 µs can qualify after copying is counted.
- After 64 lookups, a group whose savings don't cover its lookups is switched off for the rest of the question.
- Each thread has its own store, limited to 64 MB in all by default. The oldest entries go first.
- Withheld values are not kept.
- A step inside a group must also be up to date in the workspace after a hit. The kept slots are the exits only, so the inner steps are marked "skipped". A computed reference that reads a skipped step runs it. If a later change makes a step of the group due while others in it are skipped, the whole group runs or is looked up again.

A 40 by 40 table over a chain of 300 formulas that follows the row input runs that chain 1,600 times today, in 509 ms. One row of 40 takes 17 ms. By grouping it runs the chain 40 times.

### 6.5 Data tables

A data table is a question with a state per cell. Today each cell starts anew (`data_table::evaluate_cell`), sharing only the list of affected formulas. In stage 3 the first cell of a table prepares a model for the table's inputs and its formula cells. The other cells run as states of it.

Excel's order matters here and stays: a row or column value that itself reads an input cell is worked out while the values of the table cell before still stand (`before` in `data_table.rs`). Such tables keep today's route, and so do tables that are calculated while a cell they read is still due.

### 6.6 Ordinary recalculation

The same idea can help an ordinary edit, for example when a person switches a case back and forth. The gain is smaller, since inputs must be fetched and their versions recorded in any case. Only the function's own work is saved.

- Candidates are formulas on the number or plain route whose kernels took more than about 2 µs, such as `XIRR` or `YIELD`.
- The key is the values just read. A hit replaces the call of the kernel and nothing else. The certificate (`ReadCertificate`) is made from this calculation's reads, so what the result is recorded to rest on stays true.
- It is off while an observer watches evaluations, and for user functions.

First count how often inputs repeat in real use. Without that count this part isn't built. It lies in files that the engine speed work has now.

## 7. Slopes

### 7.1 What kind of model it is

Before numbers, the plan itself tells much. Each step gets a kind for how it depends on the inputs, and each slot carries the worst on its way:

`Fixed`, `Linear`, `Smooth`, `Bent`, `Jumps`, `Unknown`, in this order.

The kind is found by running the plan's instructions over kinds instead of values:

| Operation | Kind of the answer |
|---|---|
| `+`, `-`, `SUM`, a reference | The worst of its operands |
| `*` | `Linear` if only one operand varies and is linear; else at least `Smooth` |
| `/` | `Linear` if only the numerator varies; else at least `Smooth` |
| `^`, `EXP`, `NORM.S.DIST` and other smooth functions | At least `Smooth` |
| `ABS`, `MAX`, `MIN`, `IF` whose branches meet | At least `Bent` |
| `IF` with a fixed condition | The branch taken |
| `IF` with a varying condition, comparisons, `ROUND`, `INT`, anything through a text or a logical | `Jumps` |
| `INDEX` or a lookup with a fixed key | The worst of the cells it can return |
| A lookup with a varying key | `Jumps` |
| User functions, computed references that vary | `Unknown` |

This is a proof only in one direction. `Linear` is certain, up to rounding. `Jumps` means "may jump". `IF` whose branches meet at the border is reported as `Jumps`, since proving that they meet is a problem of its own.

Linear must hold for all inputs together, so the kind belongs to the slot and not to a pair of input and result. The table that says which input can reach which result comes from `reach`.

### 7.2 Exact slopes

A rule gives the slopes of one call, given its arguments and its value:

```rust
/// calc-func/src/slopes.rs, a table beside the kernels, by FunctionId.
pub struct SlopeRule {
    /// Writes the slope for each argument. `None`: no slope at this point.
    pub of: fn(args: &[f64], value: f64, out: &mut [f64]) -> Option<At>,
}
pub enum At { Smooth, Bent, Jump }
```

- The rule gets the value the exact kernel gave. `EXP`'s slope is that value. No kernel is changed, and no rule is held to Excel's last bit. It must be right to about 13 digits.
- CalcFml runs a plan over pairs of value and slopes (`eval/slopes.rs`), in the same order of operations as the number route, and with the same check of the final sum (`NearZeroGuard`). The value it finds must have the same bits as the ordinary one. Debug builds compare.
- Functions over ranges get a second form of rule, which is given the cells as a run of numbers. `SUM`, `SUMPRODUCT`, `AVERAGE`, `NPV` and `MMULT` come first.
- `IRR`, `XIRR`, `RATE` and `YIELD` are solutions of an equation f(x, a) = 0. Their slope is -f_a / f_x at the solution.
- Where several inputs are equal in `MAX`, or an `IF` stands exactly on its border, there are two slopes. The rule gives the one of the branch taken and says `Bent`.

A step without a rule is stepped on its own: each number it reads is moved a little and the formula runs again with its other values unchanged. The rest of the chain stays exact. If it reads more than 16 varying numbers, the slopes of the results behind it are found by whole trials instead.

### 7.3 Along the chain

Forward: each slot carries its slope for one direction. One pass gives one column of the table, for all results.

Backward: the forward run notes each step's local slopes on a tape. Then:

```
credit[result] = 1
for step in steps, last to first:
    if credit[step.out] != 0:
        for (slot, slope) in tape[step]: credit[slot] += credit[step.out] * slope
```

One backward pass gives a whole row: the slopes of one result for all inputs. The choice is by count: backward if there are fewer results than inputs, forward otherwise. With several results or inputs that share no step, one pass serves several of them.

Cells on the way that aren't numbers end the path. A text or a logical has no slope, so what passes through one contributes a jump and no number.

### 7.4 Slopes by steps

Where the chain can't give exact slopes, whole trials do:

- **The number of trials grows with the inputs**: one per input and direction, less where inputs never meet in a step (`reach` tells).
- **The first step** is the cube root of the noise times the input's size for two-sided slopes, about 6 × 10⁻⁶ of the input for ordinary formulas, and the square root for one-sided ones. Noise is 2⁻⁵² unless the function table says more.
- **A second step, ten times larger, checks the first.** If both agree within the expected error, the smaller error estimate stands. If not, the noise is measured with Moré and Wild's method and the step is chosen again. If they still disagree, the entry is `Jump`.
- **The step is the distance actually made**: (x + h) - x as calculated.
- At a limit the caller gives, the step goes inward.

### 7.5 What an entry says

```rust
pub enum Slope {
    /// No path from the input to the result.
    None,
    Exact { slope: f64, bent: bool },
    Steps { slope: f64, error: f64 },
    /// It jumps here, or may.
    Jump,
    No(WhyNot),   // the input or result is a text, a blank, an error; withheld; too rough
}
```

`None` is a certain zero from the graph. A slope of 0 found at a point is `Exact` or `Steps` with 0. A solver treats the two differently.

## 8. The calls

### 8.1 Rust

```rust
impl<'a> DetachedEvaluationContext<'a> {
    pub fn prepare(&self, ask: &Ask) -> Result<Prepared<'a>, PrepareRefusal>;
}

pub struct Ask<'q> {
    pub inputs: &'q [CellKey],
    pub results: &'q [CellKey],
    pub draws: Draws,              // AsShown, or Run(u64)
    pub user_functions: UserCalls, // Withhold, or OnThisThread(&CallableTable)
    pub remember: usize,           // bytes; 0 switches it off
    pub precision_as_displayed: bool,
}

pub type Answer = Result<CalcValue, Withheld>;

impl Prepared<'_> {
    pub fn structure(&self) -> &Structure;
    pub fn workspace(&self) -> Workspace;

    /// One state, all inputs in the order asked.
    pub fn values(&self, at: &mut Workspace, state: &[CalcValue], out: &mut [Answer]);
    /// The state the workspace holds, with a few inputs changed.
    pub fn change(&self, at: &mut Workspace, to: &[(usize, CalcValue)], out: &mut [Answer]);
    /// The same as `values`, when all inputs are numbers. NaN never stands for a reason:
    /// the first result that is no number is named in the error.
    pub fn numbers(&self, at: &mut Workspace, state: &[f64], out: &mut [f64]) -> Result<(), NoNumber>;
    /// Many states on several threads. Returns how many were done.
    pub fn many(&self, states: States<'_>, threads: usize, enough: &(dyn Fn() -> bool + Sync), out: &mut Answers) -> usize;

    pub fn slopes(&self, at: &mut Workspace, state: &[CalcValue], out: &mut SlopeTable);
    pub fn gradient(&self, at: &mut Workspace, state: &[CalcValue], weights: &[f64], out: &mut [Slope]) -> Answer;
    pub fn along(&self, at: &mut Workspace, state: &[CalcValue], direction: &[f64], out: &mut [Slope]);
}

pub enum Withheld {
    Uncalculated(CellKey),   // a cell it reads has no value yet
    Circular(CellKey),
    DataTable(CellKey),
    UserFunction(CellKey),   // not allowed by the caller, or waiting
    OutsideData(CellKey),    // RTD, cube, with other arguments
    NotModeled(CellKey, NotModeled),
}
```

`PrepareRefusal` covers what makes the whole question impossible: another revision, a doubled input, an input inside an array or a table, or a base that doesn't agree with the published values. Everything else is said per result.

### 8.2 Use cases

**Goal Seek.** One input, one result, the search that imitates Excel's.

```rust
let model = context.prepare(&Ask::numbers(&[changing], &[target]))?;
let mut at = model.workspace();
let found = goal_seek::search(start, goal, tolerance, limit, |x| {
    let mut y = [0.0];
    model.numbers(&mut at, &[x], &mut y).map(|()| Some(y[0]))
})?;
```

If the answer is withheld, today's route runs. The final value is entered once, as an ordinary edit. Workbooks with user functions keep today's route, because the number of calls is visible.

**A choice between texts.** The input is a scenario name, and the results are a price and a verdict.

```rust
for name in ["Low", "Base", "High"] {
    model.values(&mut at, &[CalcValue::text(name.into())], &mut out);
    // out[0] = 118.4, out[1] = "OK"; for a name the lookup doesn't know, both are #N/A
}
```

**A sensitivity picture** of 40 inputs and 3 results: `many` with 40 × 9 states that each differ from the base in one input. By section 5.7 each costs only what follows that input.

**A linear model.** `structure()` says `Linear` for the objective and all constraints. One call of `slopes` at any point is the matrix. The simplex method runs without the workbook, and `values` gives the final answer's own bits. If the recalculated constraints miss by more than the tolerance, the coefficients are taken again at the answer.

**GRG.** At each point `slopes` for the constraints in use, or `gradient` with their multipliers as weights; then `numbers` along the search line. An error value or a withheld answer is a wall: the step is halved.

**Whole numbers.** Each branch owns a `Workspace`. Fixing one variable is a `change`. A branch that is given up drops its workspace.

**Evolutionary search.** `many` over a population. Children that differ in few genes from a parent are placed next to it.

**Simulation.** `Draws::Run(k)` with k = 1, 2, 3, for each case with the same k. The cases then differ by their inputs and not by luck.

### 8.3 C library and contract

The C library gets the same calls in `calc-hosting-ffi/include/dnacalc.h`, with `dna_value`, which has all types already:

```c
typedef struct dna_model dna_model;
int32_t dna_model_prepare(dna_workbook *book, const dna_char *inputs, const dna_char *results,
                          const dna_model_settings *settings, dna_model **model);
int32_t dna_model_values(dna_model *model, const dna_value *states, uint32_t count, const dna_table **answer);
int32_t dna_model_slopes(dna_model *model, const dna_value *state, const dna_slope **slopes, uint32_t *count);
void    dna_model_free(dna_model *model);
```

A withheld answer is an empty cell with `DNA_UNSUPPORTED` as its state. An edit of the workbook makes the model answer `DNA_REFUSED` until it is prepared again. A C program can't be held to Rust's borrowing, so this model holds its own copy of what it needs.

`WorkbookQuery::Trials` in the skin contract stays as it is (1.118). `Slopes` becomes a second query when the view needs it.

## 9. Changes to the present code

| File | Change | Stage |
|---|---|---|
| `calc-engine/src/prepared/` (new) | `build`, `slots`, `run`, `reader`, `remember`, `structure`, `slopes` | 1 to 4 |
| `calc-engine/src/data_table.rs` | `Trials::values` calls the prepared model; `placed`, `blocks` and `filled_in` move to a shared place; `WhatIf` stays for tables, then only for tests | 1, 3 |
| `calc-engine/src/recalc.rs` | `schedule` and the kept orders become readable by the new module. No change of behaviour | 1 |
| `calc-engine/src/detached.rs` | `prepare` beside `trials` | 1 |
| `calc-engine/src/random.rs` | A run number in the seed | 1 |
| `calc-fml/src/eval/numbers.rs`, `plain.rs` | A variant of each route that takes places instead of addresses | 1, by the engine speed work |
| `calc-fml/src/eval/mod.rs` | `CompiledPlan::repeats(settings)` beside `follows_from_reads`; a test for computed references | 2 |
| `calc-fml/src/eval/slopes.rs` (new) | Plans over values with slopes; plans over kinds | 4 |
| `calc-func/src/slopes.rs` (new) | The rules | 4 |
| `calc-func/src/udf.rs` | `UserFunction::repeatable` | 2 |
| `calc-host/src/trials.rs`, `response.rs`, `session.rs` | Use the calls of section 8 | 1, 4 |
| `calc-hosting-ffi` | The C calls | after 4 |

**The engine speed work goes on beside this.** It gives the ordinary recalculation a kept block: the order with a place for each input. The prepared model needs the same block. It must be readable without publishing, hold any value, and be usable by several threads. If the block comes first, `build` takes order and places from it. If not, `build` makes its own and changes over later. Both must not stay.

## 10. How Excel's features fare

| Feature | First version |
|---|---|
| Defined names, tables, structured references, 3-D references | As written references. The plan has placed them already |
| `INDIRECT`, `OFFSET`, `A1:INDEX(...)`, `A1#` | Work, by section 5.4 |
| Dynamic and old array formulas | Work, on the general route |
| Lookups, `SUMIFS` and the like | Work. Fixed tables share their index |
| `SUBTOTAL`, `AGGREGATE` | Work. Hidden rows are those of the base |
| Precision as displayed | Works. Every step is then `Jumps` |
| Lotus evaluation of a sheet | Works, on the general route |
| Circular references | Withheld, with or without iteration |
| Results behind a data table | Withheld, as in `Trials` today |
| Pivot tables, `GETPIVOTDATA` | The base's pivot values. An input inside a pivot's source doesn't refresh it, as in Excel |
| Conditional formats, charts, validation | Not part of a trial |
| Filters and hidden rows that depend on values | Stay as they are |

A solver that must work with circular models or tables uses the ordinary route through rule 8 of section 2.

## 11. Tests and stages

**The main test** is a comparison of three routes over the same states: the prepared model, `WhatIf`, and entering the values followed by a recalculation. It asks for `identical`, on all engine fixtures and the real Solver workbooks. `calc-host/tests/trials.rs` does this for two of the three today.

Beside it:

- **Types.** For each input, states with a number, -0, a subnormal, a text, a text that looks like a number, an empty text, TRUE, an error and a blank, in every order. The order matters, because a slot changes its kind.
- **Incremental against full.** Random series of `change` calls, each compared with a fresh `values`.
- **Moving references.** `INDIRECT` that points forward in the order, at an unneeded formula, at itself, and at a spill that shrinks.
- **Threads.** 1, 2 and 8 threads, with remembering on and off, give the same bits.
- **Remembering.** A test build answers from memory and also calculates, and compares.
- **Slopes.** Each rule against two-sided steps in 100-digit arithmetic, not against our own kernels alone.
- **Fuzzing.** The workbook fuzzer (`docs/design/workbook-fuzzer.md`) gets a "trial against edit" check.

| Stage | Contents | Done when |
|---|---|---|
| 1 | Prepare, full trials, `change`, any value, threads. `Trials` and Goal Seek on it | Same bits everywhere. No model slower than `WhatIf`. At least 20 times faster than edit and recalculate for the median real set-up |
| 2 | Fixed ranges shared, remembering by inputs and by reads | A table of 40 by 40 over the chain of 300 at least 10 times faster. No model more than 3% slower with it on |
| 3 | Data tables on the prepared model | All data table tests, same bits, `growth` benchmark no worse |
| 4 | Structure, slopes by steps, rules for some 30 functions | Each rule within 10⁻¹² of the reference where the function is smooth. All slopes of one result in at most 2 trials for the three large test models |
| 5 | C calls, then the Solver | Its own spec |

If stage 1 misses its number of 20, the reason is profiled before stage 2 begins. The trial version reached about 50 times on 51 real set-ups, with numbers only.

## 12. Open questions for the reviewer

1. **Is pulling inside a fixed order sound in all cases?** Section 5.4 argues that the affected set is complete and that running a step early changes nothing. The doubtful cases are arrays whose extent changes, and computed references into areas such arrays may fill.
2. **Should slots keep numbers apart from other values, or hold `CalcValue` throughout?** The first is faster and has two forms of one value. The second is simpler.
3. **Is comparing the base with the published values the right gate?** It could refuse models that are fine, for instance where a published value is out of date in a way we can explain.
4. **Is grouping by inputs enough, or does the narrow place in the chain matter in practice?** An answer needs an argument about real models, not a more general algorithm.
5. **Which owner should a long search have?** A copy of the engine state per question is simple and costs time and memory with the size of the workbook. The alternative is a prepared model that owns its steps, its fixed cells and its fixed ranges. It then can't answer a computed reference to a cell it doesn't hold.
6. **Is it right to allow user functions in trials at all**, given that their number of calls and their order differ from a recalculation?
7. **Is `Linear` as defined safe for the simplex method**, when the coefficients come from a calculation with rounding, and a formula's final `+` or `-` that comes out very near zero is set to zero (`NearZeroGuard`)?

## Appendix A. What was measured

On 28 December 2026, with an unpublished trial version on an Intel server at 2.1 GHz, one thread, numbers only. Every value had the same bits as an ordinary recalculation.

| Case | Edit and recalculate | `WhatIf` | Prepared, trial version |
|---|---|---|---|
| Real Solver set-ups, constraints included, 51 set-ups in 16 files, median | 65 µs | 4.75 µs | 1.3 µs |
| Chain of 1,000 formulas | 1.5 ms | 2.8 ms | 0.2 ms |
| Option book, 3,001 formulas | 6.9 ms | 5.1 ms | 2.7 ms |

- In the chain's ordinary edit 9% of the time is arithmetic. The rest is accepting the edit (16%), publishing (15%), recording reads (14%), stamps (19%), fetching values (12%), choosing what to run (9%) and setting up (6%). The dependency graph isn't rebuilt.
- All 3,002 slopes of one result, by one backward pass, cost about 1.1 trials.
- A data table of 40 by 40 over a chain of 300 takes 509 ms, 318 µs for each cell. A row of 40 takes 17.2 ms.
- `XIRR` stops its iteration early. Slopes by very small steps were wrong by 10% there. `ROUND` and `DB` jump.
- The micro-measurements of sections 4.2 and 6.4 vary between runs: 0.9 to 1.1 ns for an `f64` slot, 2.8 to 4.6 ns for a number as `CalcValue`, 18 to 30 ns for a lookup by two numbers.
