# Many states of one workbook: implementation spec

Status: third version, 29 December 2026. It replaces the second, which described a separate prepared model. That model isn't needed: section 5 says what was dropped, why, and what would bring each part back.

Code references are to DnaCalc master at `84cf366a3`. Appendix A has the measurements, Appendix B what Excel does, and Appendix C what became of the review's findings.

## 1. The decision

Goal Seek, the Solver and the What-if view all ask one question: what would these results be if these inputs held these values? The engine already answers it. `Trials::values` in `calc-engine/src/data_table.rs` evaluates again only the formulas behind the changed cells, through the ordinary evaluator, and writes nothing.

On 139 real Solver set-ups it gave the same bits as real entries for every value it answered, and a state takes 16 µs in the median. So:

- **We build no second model.** Today's trial code stays the only one, for data tables, the view and every search.
- **Goal Seek moves onto it**, and is corrected where Excel's answers show that ours differs.
- **The Solver gets one small interface** with two roads behind it: try, or enter and calculate.
- **Slopes come from trials**, with the same steps as Excel's Solver takes.
- **Three small changes make trials faster.** Each is separate and stays only if it measures better.

## 2. The exact scenarios

Times are for one state in the 139 set-ups, one thread. The numbers of states come from our Excel trials of 28 December, where they are marked, and otherwise from the view as it is built or from an assumption, as said.

| Scenario | What changes between states | States | Results read | With trials, median and worst workbook |
|---|---|---|---|---|
| Goal Seek | one number | 1 to 101 (Excel, 7 cases) | 1 | 2 ms and 1.9 s |
| Solver, GRG | all changing cells along a line; one at a time for slopes | 38 to 66 for 2 cells (Excel) | objective and constraints | 1 ms and 1.2 s |
| Solver, Simplex LP | a few points, then one cell at a time | 10 for 2 cells (Excel) | the same | under 1 ms and 0.2 s |
| Solver, Evolutionary | any | 10,000 (assumed) | the same | 0.2 s and 3 minutes |
| What-if, a mark is dragged | one input, any type | 1 per picture | a few | immediate, and 19 ms |
| What-if, curves | one input at a time | about 150 (assumed: 10 inputs, 15 points) | a few | 2 ms and 2.8 s |
| Data table | one or two inputs | one per cell, in a recalculation | 1 | as today |
| Simulation (not built) | all uncertain inputs | 10,000 (assumed) | a few | 0.2 s and 3 minutes |

What follows from this:

- **The sizes are small.** The set-ups have 2 changing cells in the median and 200 at most. A quarter of them need more than 72 µs for a state, and a tenth more than 0.37 ms.
- **The ordinary road is the slow one**: 0.35 ms in the median, but 30 ms for a tenth of the set-ups and 0.17 s for the worst. Goal Seek takes a slower one still, a full calculation for each trial, which is up to 0.1 s in these workbooks.
- **Three scenarios can take more than two seconds**, and only in the largest workbooks: curves, an evolutionary search and simulation. The last two aren't being built now.
- **A search can meet every type.** A changing cell is a number in Goal Seek and the Solver. In the view it can be a text, a logical or blank. Results can be any value in all of them.

## 3. What must hold

1. **Same bits.** A trial gives the value, type and error that entering the same values in a copy would give, with the same clock and the same random numbers.
2. **Refuse, don't guess.** Where that can't be promised, the answer is a reason that names what stands in the way.
3. **Every calc value.** Inputs and results are `CalcValue`s. Numbers have a shorter route inside the evaluator and no other privilege.
4. **Nothing is touched.** No result, tick, event or view changes, and no macro or add-in function runs.
5. **One evaluator.** The speed-ups of section 4.5 change when a formula is evaluated, never how.

The judge of rule 1 is the ordinary recalculation after an ordinary entry.

## 4. What is built

### 4.1 The test on real workbooks

The comparison behind section 1 becomes a tool in the repository: for a list of set-ups it tries four states, enters the same states, and reports how many values are asked, the same, different and refused. The workbooks aren't in the repository, so it takes a folder, like the other tools for real files. The random sheets of arrays (`trials_among_arrays_give_what_an_entry_gives` in `calc-host/tests/trials.rs`) stay beside it.

Every later step runs it before and after.

### 4.2 Trials that stay open

`HostState::trials` prepares anew for each question: 58 µs in the median and 31 ms in the worst set-up. A search asks many questions of one unchanged workbook. So the preparation can be held:

```rust
impl HostState {
    /// Trials of the workbook as it stands. The borrow keeps it from changing meanwhile.
    pub fn with_trials<T>(&self, search: impl FnOnce(&Trials<'_>) -> T) -> Result<T, String>;
}
```

`HostState::trials` is then a few lines over it. `Trials` already keeps the affected formulas for each set of changed cells.

### 4.3 Two roads for a search

A trial can't stand in for a calculation that somebody outside could notice. In our Excel trials both searches really write each state: the Solver raises `Change` and `Calculate` for each one, and Goal Seek raises `Calculate`, once per state, after the search has ended.

```rust
/// Where a search gets its values from.
pub(crate) trait States {
    /// The results with the inputs at these values, or why there are none.
    fn at(&mut self, inputs: &[f64]) -> Vec<Result<CalcValue, NoValue>>;
}
```

| Road | What it does | When |
|---|---|---|
| Tried | `Trials::values` | Nobody could tell the difference |
| Entered | Writes the inputs, calculates, reads | A macro, an add-in or a COM client listens to those events; the workbook uses VBA or add-in functions; or a trial was refused |

- The road is chosen once, before the first state. If a trial is refused on the way, the search begins again from the untouched workbook on the other road.
- Both roads end alike: the final values are entered and calculated in the ordinary way, as one step of Undo, and that calculation decides what is reported.
- `Calculate` is raised as often as Excel raises it only on the entered road. On the other nobody listens.
- **Random numbers**: Excel draws them anew for each state, so a search whose results follow from them is a search in noise. If a volatile formula lies behind a result, the entered road is taken.

### 4.4 Goal Seek

The search in `calc-host/src/goal_seek.rs` stays, and calls `States` instead of a full calculation. Excel's answers show four differences to repair at the same time (Appendix B):

1. An empty changing cell is tried as 0 at once. Ours leaves it empty and may report success without writing anything.
2. An error at the first trial doesn't end the search. Ours raises an error.
3. The steps differ in the last bit: Excel tries 1.31 as `3FF4F5C28F5C28F6`, ours as `…F7`.
4. On a plateau (`=ROUND(A1,0)`, goal 2.5) the paths part after 32 trials.

A user function anywhere in the workbook runs in every one of Excel's trials, also one that doesn't read the changing cell. That's why the entered road calculates in full for Goal Seek, as it does today. For the Solver it calculates only what follows from the inputs, as Excel does.

### 4.5 Faster trials

All three are inside `WhatIf` and its helpers, and none changes the interface.

**A flat store.** A state holds its values in a map by formula. The affected formulas are already a sorted list, so their position in it can be the index:

```rust
/// What one state holds of each affected formula, by its place in `Affected::cells`.
struct Held(Vec<Standing>);
enum Standing { Open, Running, Done(Result<SpillOutcome, NotModeled>) }
```

`Open`, `Running` and `Done` are today's "not in the map", `None` and `Some`. The list and the evaluator's scratch space are kept from one state to the next.

**An order that is only a hint.** Today a formula is evaluated when another asks for it. A long chain is followed to a depth of 16, dropped and started again, which makes it slow. The first state notes the order in which formulas were finished. Later states run through that order first and are then read as today.

- The order never decides a value. A formula that isn't ready is asked for as before, so a moving `INDIRECT` is safe.
- A formula that gives no value while running ahead is set back to `Open`, and what it noted is forgotten. If a result really needs it, it's asked again and the refusal is told then.
- With an array among the affected formulas there's no running ahead, because the order of arrays can decide who gets a cell.

**The route for plain values.** `WhatIf` takes the short route for formulas over numbers and not the one for texts, logicals and dates (`over_plain_values`), which the ordinary recalculation has. It gets it on the same conditions.

The store and the order made a chain of 1,000 formulas 4.4 times faster. In the 19 slowest real set-ups they took up to 30% off the time, and in the largest a quarter. The plain route took off another 10 to 20% where a model has many texts and logicals, and nothing elsewhere. In real workbooks the time goes into evaluating formulas, so work on the evaluator helps trials more than any of this.

### 4.6 Slopes

```rust
pub(crate) enum Steps { Forward, Central }

/// How each result moves with each input at this point: one row for each result.
pub(crate) fn slopes(states: &mut dyn States, at: &[f64], steps: Steps) -> Result<Vec<Vec<f64>>, NoSlope>;
```

- **The step is Excel's**: 0.000001 times (1 + the size of the input). It was the same in all our trials, forward and central.
- The distance is taken between the two numbers really tried, so rounding of the input doesn't falsify it.
- A result that isn't a number has no slope, and `NoSlope` names the cell. A slope across a jump, as with `ROUND`, is what the cells do over that distance. Excel's Solver sees the same.
- It costs one state per input, or two. For the 200 inputs of the largest set-up that's 35 ms.

For the simplex method the same function gives the matrix, with a step of 1, as Excel does it.

These are the numerical derivatives the engine offers. They become public, in Rust and in the C library, when the Solver has used them and their shape has settled.

## 5. What is left out, and what would bring it back

| Part of the second version | Why it goes | It comes back if |
|---|---|---|
| A prepared model beside `WhatIf`, with its own slots, places, readers and ranges | A simple change of today's code gives the same bits, covers arrays, `INDIRECT` and tables, and is fast enough. The trial version of the model couldn't take the large real set-ups at all | the evaluator gets so fast that looking up cells is the larger part |
| `abilities()` of each plan | A trial isn't given what it may not use: no user functions, no RTD. The evaluator then refuses by itself | a function turns up that observes more than it reads and gives other bits than an entry |
| Changing a few inputs, with due marks and early stops | Keeping the values of the state before does most of it, in about 20 lines. Tried: 2 to 5 times faster for 20 to 200 inputs, nothing for few inputs or where everything follows from each | a search with many inputs is too slow |
| Remembering groups by input | For real set-ups no use was found. A table of 40 by 40 over a long chain would gain | real data tables turn out slow for this reason |
| Slopes by calculus, backward pass, kinds of formulas | With 200 inputs at most, steps are enough, and they are what Excel's Solver sees | set-ups with thousands of inputs matter, or a solver of our own needs exact slopes |
| Threads | One trial is too short to share, and searches wait for their answers | simulation or an evolutionary search is built. States are independent, so each worker takes some |
| Snapshot, workspaces, editions | The borrow in `with_trials` does this | a search has to go on while the person edits |
| Calls in the C library | Nobody needs them before the search works | a program asks for trials or slopes |

## 6. What a caller gets when a trial can't answer

| The result depends on | Answer |
|---|---|
| An error such as `#N/A` | The error. It's a value |
| A circular reference | Refused. In 4 of the 139 set-ups. The entered road serves |
| A data table that the inputs reach | Refused. The entered road serves |
| A user function, RTD, or an unknown function | Refused, or `#NAME?` where the ordinary calculation gives that |
| A formula waiting for a calculation in manual mode | Calculated in the trial, as an entry would |
| A link to another workbook | The value the file holds |
| Random numbers | In the view, the numbers as shown. A search takes the entered road |

## 7. Order of work

| Step | Contents | Done when |
|---|---|---|
| 1 | The test on real workbooks (4.1) | It runs over the 139 set-ups and shows no difference |
| 2 | Goal Seek: Excel's 21 cases as tests, the four repairs, then the two roads and `with_trials` (4.2 to 4.4) | Every trial of the search has Excel's bits. In the largest set-ups it's at least ten times faster |
| 3 | Faster trials (4.5), one change at a time | No difference in the test. Each one faster in the chain or in the large set-ups, none slower beyond the noise |
| 4 | Slopes (4.6), with the Solver's own spec | They match Excel's steps in our trials |

Steps 1 and 2 give something a person notices: Goal Seek that ends where Excel ends, and at once. Step 3 is the least urgent. If its gain in real workbooks doesn't matter by then, only the order is worth having, for long chains.

## 8. Still open

1. **What does Excel's Solver do at a limit?** Our cases don't show how it takes a slope where the step would leave the allowed range.
2. **Which events matter?** The rule in 4.3 takes the slower road when anybody listens. How many real workbooks with a Solver set-up have such a macro isn't counted.
3. **The 4 set-ups with a circular reference** are large project models. The entered road takes about 20 ms for each state there.

## Appendix A. What was measured

On 29 December 2026, on a cloud machine with Intel processors, one thread for each run. The set-ups are the 139 different ones in our real workbooks. Each was tried with four states, all changing cells moved.

| Per state | Median | Three quarters below | Nine tenths below | Largest |
|---|---|---|---|---|
| Trial | 16 µs | 72 µs | 0.37 ms | 19 ms |
| Entry and recalculation | 0.35 ms | 9.6 ms | 30 ms | 169 ms |
| Preparing the trials, once | 58 µs | 1.3 ms | 4.6 ms | 31 ms |

- **Same bits**: 8,016 values asked, 7,964 the same, none different, 16 refused, and 36 where the entry gives no value either.
- **A full calculation**, as Goal Seek does for each trial today, took 1 to 107 ms in 16 of the larger workbooks.

The faster forms were measured on the code just before the repairs of 29 December:

| Case | Today | Flat store and order | With the plain route too |
|---|---|---|---|
| Chain of 1,000 | 2.6 ms | 0.59 ms | not measured |
| Largest set-up, 3,972 formulas | 18.2 ms | 13.7 ms | the same |
| Next, 1,923 formulas | 5.7 ms | 5.6 ms | about a sixth less |
| 560 to 840 formulas, 4 set-ups | 1.2 to 1.6 ms | 1.1 to 1.2 ms | 5 to 25% less |
| 488 formulas, 4 set-ups | 0.6 ms | 0.4 to 0.5 ms | the same |

A profile of a large set-up shows no single cost: no part takes more than about 6%.

## Appendix B. What Excel does

Excel 16.0.20729 on 28 December 2026, read from our own cells, user functions and events. All 37 cases are in the project files, `goal-seek-and-solver.tsv`.

**Goal Seek**

- An empty changing cell is tried as 0 first. With `=IF(ISBLANK(A1),1,A1)` and goal 1 it ends at 0.99943359375 after 23 trials, and the cell is no longer empty.
- With `=IF(A1=0,NA(),A1)` and goal 5 it goes on after the error. It ends without success after 83 trials and leaves 335544.32.
- With `=ROUND(A1,0)` and goal 2.5 it gives up after 101 trials and leaves -10,995,116,274.84.
- With `=A1*A1` and goal 2 it ends at 1.41421126252652 from 1, and at 1.41422448793773 from an empty cell.
- Every user function in the workbook runs once in every trial, also one that doesn't read the changing cell. Under manual calculation the goal cell's function runs just as often.
- `Calculate` is raised once for each trial, all after the search: each event already sees the final value. `Change` isn't raised.

**Solver**

- Each state is written: `Change`, a calculation of what follows from it, `Calculate`. The same under manual calculation.
- Slopes: one cell at a time, by 0.000001 × (1 + size). At 1 it tries 1.000002, and with central steps 0.999998 as well.
- GRG took 66 calculations for a smooth function of two cells with forward steps and 38 with central ones; with a constraint 44 and 47.
- Simplex LP took 10 for two cells: the origin, 8, 4 and 1 in both cells, the origin again, then 1 in one cell after the other, the start, and the answer twice.
- The last calculation is made with the values that stay. "Discard" writes the first values back, as one more change.
- Maximizing A1 up to 2 with `(1E16+A1)-1E16 <= 0` gives 2 with both methods, and the sheet itself shows the constraint as 0 there.

## Appendix C. The review's findings

The review was done by GPT-6.3 Astra on 28 December 2026, on the first version. This version hasn't been reviewed.

| Finding | Subject | Now |
|---|---|---|
| F1 | `COUNTBLANK` and `DCOUNT` notice rows outside their ranges | Excel does the same. The judge is the ordinary recalculation |
| F2 to F5, F7, F16, F22 | Arrays, values out of date, computed reads of tables, precision as displayed | Repaired in `data_table.rs`, with tests |
| F6 | Changes of inner cells of an array | Nothing stops early any more, so it can't arise |
| F8 | Random runs | Simulation isn't built. A search takes the entered road |
| F9 | User functions and the order of states | They never run in a trial (4.3) |
| F10 | Goal Seek's first trial | Excel writes 0. The second version had this wrong (4.4) |
| F11 to F14 | Kinds, calculus, borders, responses | Left out. Slopes are what the cells do over Excel's step |
| F15 | Running totals | Left out |
| F17 | Affected and order are two questions | The order is a hint and decides nothing (4.5) |
| F18 to F20 | Marks, skipped steps, unclean groups | Left out |
| F21 | The comparison at the start | Replaced by the test on real workbooks |
| F23 | Blank values on the plain route | That route gives way for a blank, as in a recalculation |
| F24 | A stop in the middle | `HostState::trials` stops between states only, and answers those that are done |
| F25 | Memory, and two forms of a value | One list for each set of changed cells; `CalcValue` throughout |
