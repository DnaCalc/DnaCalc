# Fast-calc and gradients for Goal Seek, Solver and What-if: implementation spec

Status: fifth version, 29 December 2026. Only the first repair in 4.2 is built. New here are the gradients (4.5) and one table of what each kind of formula allows (section 6); both were tried in a copy of the engine, and nobody else has reviewed them yet. The rest is the fourth version, which took in an independent review of the third version, which found no fundamental concern and five substantial faults, nearly all in the part on Goal Seek. Appendix C lists them.

Code references are to DnaCalc master at `84cf366a3`. Appendix A has the measurements, Appendix B what Excel does.

## 1. The decision

Goal Seek, the Solver and the What-if view all ask one question: what would these results be if these inputs held these values? The engine already answers it. `Trials::values` in `calc-engine/src/data_table.rs` evaluates again only the formulas behind the changed cells, through the ordinary evaluator, and writes nothing.

**The words used here:**

- A **trial** is one set of input values that is tried, whichever way its results are worked out. Goal Seek makes one trial after another.
- **Fast-calc** works out a trial on the side. It evaluates only the formulas behind the changed cells, writes nothing, raises no events and calls no VBA or add-in function. This is the code above, called `Trials` today.
- A **slope** says how much a result changes for a small change of one input. A **gradient** is a row of slopes: of one result for all inputs. **Forward** works from an input to all results, **backward** from a result to all inputs.
- **Sheet-calc** works out a trial in the cells: it writes the values and recalculates the workbook as usual. Excel does it this way.

In the real Solver set-ups we have, fast-calc never gave a value that differs from sheet-calc. It is also fast enough: 22 µs for a trial in the median. So:

- **We build no second model.** Today's fast-calc code stays the only one. Every gain in the engine's speed is then a gain for searches too.
- **Three faults in today's fast-calc are repaired first.** The review reproduced them outside those set-ups (4.2). The first is already repaired.
- **Goal Seek moves onto fast-calc**, and uses sheet-calc where fast-calc can't answer.
- **Its search is corrected separately**, because that needs new answers from Excel.
- **Gradients come from the same code.** After a trial by fast-calc, the engine can give the slope of every result for every input. In the real set-ups this costs about as much as one more trial, however many inputs there are (4.5).
- **What stands in the way is written in one place**: one function in the code and one table here (section 6) say which formulas break fast-calc or a gradient.
- **The Solver gets its own spec.** This one gives it, or any other optimizer, values and gradients to work with.

## 2. The exact scenarios

Times are for one trial in the real set-ups, one thread. The numbers of trials come from our Excel runs of 28 December, where they are marked, and otherwise from the view as it is built or from an assumption, as said.

| Scenario | What changes between trials | Trials | Results read | Fast-calc for all of them, median and worst workbook |
|---|---|---|---|---|
| Goal Seek | one number | 1 to 101 (Excel) | 1 | 2 ms and 1.9 s |
| Solver, GRG | all changing cells along a line; one at a time for slopes | 28 to 66 for 2 cells (Excel) | objective and constraints | 1 ms and 1.2 s |
| Solver, Simplex LP | a few points, then one cell after the other | 10 for 2 cells (Excel) | the same | under 1 ms and 0.2 s |
| Solver, Evolutionary | any | 10,000 (assumed) | the same | 0.2 s and 3 minutes |
| What-if, a mark is dragged | one input, any type | 1 per picture | a few | immediate, and 19 ms |
| What-if, curves | one input at a time | about 150 (assumed: 10 inputs, 15 points) | a few | 3 ms and 2.8 s |
| Data table | one or two inputs | one per cell, in a recalculation | 1 | as today |
| Simulation (not built) | all uncertain inputs | 10,000 (assumed) | a few | 0.2 s and 3 minutes |

What follows from this:

- **The sizes are small.** The set-ups have 2 changing cells in the median and 200 at most.
- **Sheet-calc is about ten times slower**: 0.24 ms in the median, 10 ms for a tenth of the set-ups, 95 ms for the slowest. Goal Seek today takes a full calculation for each trial, which is slower still.
- **Three scenarios can take more than two seconds**, and only in the largest workbooks: curves, an evolutionary search and simulation. The last two aren't being built now.
- **A search can meet every type.** A changing cell is a number in Goal Seek and the Solver. In the view it can be a text, a logical or blank. Results can be any value in all of them.

## 3. What must hold

1. **Same bits.** Fast-calc gives the value, type and error that the judge gives.
2. **Refuse, don't guess.** Where that can't be promised, the answer is a reason that names what stands in the way.
3. **Every calc value.** Inputs and results are `CalcValue`s. Numbers have a shorter route inside the evaluator and no other privilege.
4. **Nothing is touched.** No result, tick, event or view changes, and no macro runs. No VBA or add-in function runs, except one that declares that its answer follows from its arguments alone.
5. **One evaluator.** A speed-up may change when a formula is evaluated, never how.

**The judge** is sheet-calc, done with care: a program stores the same values in a copy with `CellEdit::Set` and then calculates everything that waits, with the same clock and the same random numbers. It isn't a person typing: the text `5` stays a text, and a cell's number format changes nothing. It also calculates in manual mode, where typing alone would not.

## 4. What is built

### 4.1 The test on real workbooks

`trials_in_workbooks_give_the_bits_of_a_calculation` in `calc-host/tests/trials.rs` already compares fast-calc with sheet-calc in real workbooks from a folder (`TRIAL_FOLDER`). It is extended, not doubled:

- **It reads the Solver's own names** from each workbook (`solver_adj`, `solver_opt`, `solver_lhs1` and so on), so no prepared list is needed. A workbook without them is tried as today.
- **It makes seven trials for each set-up**: a small move of all inputs, double, the other sign, zero, a half, one more, and one input alone.
- **It counts the values that moved**, not only those that agree. A set-up whose results don't follow from the inputs proves nothing and is counted apart.
- **The fixture `countblank-blocks`**, left out today, comes in with the repair below. `creator-cse-sequence-reverse` stays out: an array that reads its own cells depends on the order of calculation.

It compares the engine with itself. That the engine agrees with Excel is the task of the other tests.

### 4.2 Four repairs to today's fast-calc

The What-if view and data tables use this code already, so these are worth making whatever becomes of the rest.

| Fast-calc today | Example | Repair |
|---|---|---|
| A formula with a VBA or add-in function gives `#NAME?`, which other formulas then turn into ordinary numbers | With 2 in A1, `=IFERROR(AddFunc(A1),-7)`: fast-calc -7, sheet-calc 4002 | `WhatIf::evaluate` refuses a formula with such calls, as `recalc.rs` does when it has no functions. Done in `f840780d4`. A function that declares itself free of side effects is let in |
| A criterion of a D function that calls such a declared function doesn't find it | `=DSUM(D1:D3,1,E1:E2)` with `=D2>AddFunc(A1)-3` in E2: fast-calc 0, sheet-calc 9001 | `WhatIf::evaluate` passes the functions on whenever the plan runs criteria, as `needs_functions` in `recalc.rs` decides. Found while making the table in section 6 |
| `COUNTBLANK` gets no answer to "do these rows hold a cell", and leaves out Excel's extra count of whole blocks | A1 and A5000 filled, `=COUNTBLANK(A1:C100)`: fast-calc 299, sheet-calc 335 | `WhatIfReader` answers `rows_hold_a_cell` as the ordinary reader does, with the changed cells added |
| `DCOUNT` and its family see the last used row without the changed cells | A criterion that reads H30, with -1 in it: fast-calc 3, sheet-calc 29 | `last_used_row` takes in the changed cells, as `is_formula` beside it does |

A data table over such a function still shows `#NAME?`, as before. What it should show is Excel's to say, and is asked with the other questions in 4.6.

### 4.3 Fast-calc that stays open

The name comes first, so that the code says what this text says: `Trials` becomes `FastCalc`, `HostState::trials` becomes `HostState::fast_calc`, and `allows_trials` on a function becomes `allows_fast_calc`. The view's own question to the engine, `Trials`, keeps its name, because it does ask for a list of trials.

`HostState::fast_calc` prepares anew for each question: 58 µs in the median and 31 ms in the worst set-up. A search asks many questions of one unchanged workbook. So the preparation can be held:

```rust
impl HostState {
    /// Fast-calc over the workbook as it stands. The borrow keeps it from changing meanwhile.
    pub fn with_fast_calc<T>(&self, search: impl FnOnce(&FastCalc<'_>) -> T) -> Result<T, String>;
}
```

`HostState::fast_calc` is then a few lines over it. `FastCalc` already keeps the affected formulas for each set of changed cells.

### 4.4 Goal Seek on fast-calc

There are two callers today, and they promise different things:

- **A macro or program** (`HostSession::goal_seek`) searches in the live workbook, with the events held back until the end.
- **The dialog** (`HostSession::prepare_goal_seek`) searches in a copy and gives back an edit, which is entered later. The copy has no VBA or add-in functions.

`search` in `goal_seek.rs` already takes a closure for its values, so fast-calc and sheet-calc are a closure each, and no new interface is needed.

**Which of the two.** Both callers begin with fast-calc. They use sheet-calc for the whole search if

- the goal follows from a formula that draws random numbers (`plan().draws()`), found as `FastCalc::behind` finds tables and circles. `TODAY`, `OFFSET` and `INDIRECT` don't count: the clock stands still during a search; or
- fast-calc can't answer a trial. The search then begins again from the start. Nothing had been touched.

It doesn't matter for Goal Seek whether anybody listens to events, since Excel raises them only after the search.

**Sheet-calc**, for each trial: write the number, calculate what waits, read the goal.

- "What waits" is what an ordinary calculation works out: all that follows from the written cell, and all that was waiting before. This replaces today's full calculation. Excel does the same: a user function that doesn't read the changing cell isn't called.
- The number is written even if the cell already holds it, as at the first trial. This never changes what is found. But today's code leaves that write out and gets by because it calculates everything; an ordinary calculation would then find nothing to do, and a VBA or add-in function behind the goal would run once less than in Excel.
- A macro does this in the live workbook, the dialog in its copy, as both do now. Where the goal follows from the changing cell through a VBA or add-in function, the copy can't serve, because it has none. The dialog then searches in the live workbook with the macro's code. Found or not, it's at most one step of Undo, and after a failure the first value is put back. Today it says "Reference isn't valid."

**The end.**

| | After fast-calc | After sheet-calc |
|---|---|---|
| Found, macro | Write the last trial's value in the cell, then calculate what waits, in manual mode too | Nothing more is calculated |
| Not found, macro | The same: Excel leaves the last trial's value in the cell | The last trial stays |
| Found, dialog | Gives back the edit, which is entered as any edit is | The same |
| Not found, dialog | Gives back no edit, as today | The same |
| Events, macro | No `Change`. `Calculate` once for each trial made, after the search | The same |
| Undo | One step | One step |

- One step of Undo is our choice. Our Excel runs couldn't read it, because Undo wasn't available there.
- If this last calculation gives the goal another value than fast-calc did, that is a fault in fast-calc. Debug builds stop on it.
- A trial value that isn't a finite number ends the search with the same error in both.
- A goal that reads another workbook is refused, as today.
- **One known difference**: a volatile VBA or add-in function elsewhere in the workbook runs once at the end of a fast-calc search instead of once for each trial.

### 4.5 Gradients, forward and backward

An optimizer that knows only values must try every input to find a direction. With gradients it doesn't. The engine knows each formula and what it reads, so it can give them for much less.

**The tape.** After a trial by fast-calc, the engine writes down for each affected formula, in the order in which they finished, how much its value changes for each cell it read. An entry is (formula cell, cell read, local slope). An array has entries for each of its cells. This list is the tape, and both directions are one short loop over it:

- **Forward**: start with a change of 1 in one input, or with any direction, and add up along the tape. This gives the slope of every result.
- **Backward**: start with 1 at one result, or with a weight for each, and add up along the tape in reverse. This gives the slope for every input.

The values always come from the ordinary evaluator. The tape adds only the slopes.

**Where a local slope comes from.** Three sources, tried in this order:

1. **A rule.** For formulas over single numbers with arithmetic, `IF` and functions whose derivative is known. The first set: the operators, `EXP`, `LN`, `LOG10`, `SQRT`, `SIN`, `COS`, `ABS`, `MIN`, `MAX`, `NORM.S.DIST` and `NORM.S.INV`. The formula is walked once, and the value found on the way must have the bits of the evaluator's. If not, the rule isn't used.
2. **A sum.** `SUM`, `SUMPRODUCT` and `AVERAGE` over ranges, where the slope is 1, the other factor, or one part of the count.
3. **Small steps in one formula.** For everything else, that one formula is evaluated again by the ordinary evaluator with one number it reads moved a little up and then down. Nothing else is calculated. So every function works from the first day, and a rule only makes it faster and more exact.

The steps are 6.055E-6 of the number's size, the cube root of 2⁻⁵². If the slopes to both sides differ by more than a thousandth, steps 100 and 10,000 times as large are tried. A gap that grows with the step only means that the formula is strongly curved, and the slope of the smaller step stands. This matters: near the minimum of a square every step looks uneven, and that is where a search ends. A gap that stays is a kink or a jump. Functions that solve an equation themselves (`IRR`, `RATE`, `XIRR`, `YIELD`) stop when they are near enough, so they begin with the larger step.

**What isn't a slope is said.** Each answer is one of these:

| Answer | When | What a caller can do |
|---|---|---|
| A slope, from rules | All the way through rules and sums | Rely on it to about the last digits |
| A slope, from steps | Somewhere on the way a formula was stepped | Rely on it to about five digits |
| Doubtful, with the cell | On the way is a formula whose two sides disagree: a tie in `MAX`, `ABS` at 0, a row number in `INDEX`, a condition exactly at its border | Settle it with two whole trials, one on each side |
| None, with the reason | The result is an error or not a number, or something in section 6 stands in the way | Search without slopes |

Two things aren't visible at the point itself and come as a warning beside the slope: a rounding (`ROUND`, `INT`) is flat between its jumps, and a condition, lookup or text can switch to another branch further away.

A doubtful cell doesn't always mean a doubtful result. In four real workbooks a condition compares two sums that move together. Moved alone, either sum makes it jump. In the whole model nothing jumps, and two whole trials give 0.0065841 on both sides. So the engine reports the cell and doesn't guess.

**The interface in Rust.** Everything given and returned is a `CalcValue`; only slopes are plain numbers.

```rust
impl FastCalc<'_> {
    /// Before a search: what the results follow from, and what stands in the way.
    pub fn survey(&self, inputs: &[CellKey], results: &[CellKey]) -> Survey;
    /// One trial, with its tape.
    pub fn point(&self, inputs: &[(CellKey, CalcValue)], results: &[CellKey]) -> Point;
}

impl Point {
    pub fn value(&self, result: usize) -> &Result<CalcValue, Obstacle>;
    /// How each result changes when the inputs move along `direction`.
    pub fn forward(&self, direction: &[f64]) -> Vec<Slope>;
    /// How the results, weighted and added, change with each input.
    pub fn backward(&self, weights: &[f64]) -> Vec<Slope>;
    /// Whether every step on the way is a sum or a product with something that doesn't move.
    pub fn is_linear(&self) -> bool;
}

pub enum Slope {
    By { slope: f64, from: Source, warning: Option<Warning> },   // Source: Rules or Steps
    Doubtful { at: CellKey, slope: f64 },
    None(Obstacle),
}
```

A caller that wants the whole table of slopes goes forward if there are fewer inputs than results, and backward otherwise. A search that only needs values uses `values` as today and pays nothing for the tape.

**How the different optimizers use it:**

| Method | What it takes |
|---|---|
| Solver, GRG | One `backward` for the objective and one for each constraint that is near its limit. To follow Excel's path exactly it uses whole trials with Excel's step instead, and that stays possible |
| Simplex LP | The slopes at one point are the coefficients. `is_linear` says whether they hold everywhere. The final answer is still checked in the sheet's own values |
| Least squares, calibration | The whole table of slopes, by the shorter way |
| Quasi-Newton and interior point methods, also from other libraries | A function that gives value and gradient, which is one `point` and one `backward` |
| Second derivatives | The difference of two gradients along a direction. No code of its own |
| Integer, evolutionary, simulation | Values only |
| What-if: what matters most | One `backward` ranks every input for a result |

**The C library** gets the same four calls once Goal Seek and one gradient search have used them: open for a list of inputs and results, survey, values for many trials, and slopes in a given direction. C has no borrow that keeps the workbook still. So the open object remembers the workbook's revision, and every call after a change answers "the workbook has changed".

**What it costs.** Measured in a copy of the engine; Appendix A has the details.

| Case | One trial | The tape on top | Then all slopes of one result |
|---|---|---|---|
| Real set-ups, median | | 0.9 of a trial | less than the tape |
| Real set-ups, three quarters are below | | 2.2 trials | |
| Largest real set-up, 3,972 formulas | 20 ms | 144 ms | 0.5 ms |
| 1,000 option prices, 3,002 inputs | 4.1 ms | 5.1 ms | 1.0 ms |

Trying the 3,002 inputs one at a time takes at least 3,002 trials, about 12 s. The tape takes about 10 ms with the trial in it.

**What stays out:**

- **Precision as displayed.** Every cell is then rounded and every slope is 0 or a jump. The answer is "none", with that reason.
- **Rules for more functions** come when a real workbook spends its time in steps. A formula that is stepped over a range of 10,000 moving cells is evaluated 20,000 times, and that is where a rule pays first. Until there is one, the survey says so.
- **Slopes given by a user function itself.** A function that declares itself free of side effects is stepped like any other. A way for it to give its own slopes can come later and changes nothing above.

### 4.6 The search as Excel does it

Against the six different searches in our Excel runs, ours makes the same trials in one and parts from Excel's in five:

| Search | Excel | Ours | What is known |
|---|---|---|---|
| `=A1*A1`, goal 2, from 1 and from empty | 7 and 9 trials | As many | The last bit of one trial value differs. `let step = offset;` in place of the difference of the two inputs gives every bit of both |
| `=IF(ISBLANK(A1),1,A1)`, goal 1, from empty | 0 first, 23 trials, ends at 0.99943359375 | Success without a trial of 0. With 0 first: 6 trials, ends at 1 | Excel reaches 1 as well, where the goal is met exactly, and goes on. An exact hit at the very start does end a search. The rule isn't known |
| `=IF(A1=0,NA(),A1)`, goal 5, from empty | 83 trials, no success | An error after 1 | Excel's trials after the error are our row of steps with 18 left out. Which ones, and why it ends there, isn't known |
| `=ROUND(A1,0)`, goal 2.5 | 101 trials, no success | As many | The paths part at trial 33. The rule isn't known |

These are rules about numbers, and the repository's own rule is to add none without fresh Excel answers that didn't help to choose it. So this step begins with questions to Excel, and not with code:

1. When does an exact hit end a search: with the changing cell empty, 0 or another number, and on the first or a later trial?
2. After an error at the start, or in the middle, which steps are left out? With errors over ranges of different width.
3. On a plateau, what follows the first crossing? With `ROUND`, `INT` and a plain step, from several starts.
4. Does the rule for the last bit hold for other functions and starts?
5. What does a data table show over a cell that a VBA or add-in function reads?

### 4.7 A faster fast-calc, later

It is fast enough for Goal Seek and for the view as built. So this waits until a real workbook is slow. The order below is the order of preference:

1. **The route for plain values.** `WhatIf` takes the short route for formulas over numbers and not the one for texts, logicals and dates (`over_plain_values`), which the ordinary recalculation has. It would get it on the same conditions. Gain: 5 to 25% where a model has many texts and logicals.
2. **A flat store.** The affected formulas are already a sorted list, so a formula's position in it can take the place of the map.
3. **An order that is only a hint.** The first trial notes the order in which formulas were finished, and later trials run through it first. This and the store made a chain of 1,000 formulas 4.4 times faster and the largest set-up a quarter faster. It has a trap: if a read is refused or a kept value is read while running ahead, formulas already worked out may rest on it. That trial must then be worked out as today, not only the one formula.

Data tables use the same code, so each of these passes the repository's gate for performance changes and leaves every data table in the corpus as it is.

In real workbooks the time goes into evaluating formulas. Work on the evaluator helps fast-calc more than any of this, and helps everything else as well.

### 4.8 What the Solver's spec takes over

The Solver stays greyed out. Its spec will settle these, and Appendix B has what we know of each:

- **When to use the gradients of 4.5 and when Excel's own steps.** Excel moves each input by 0.000001 × (1 + its size), backwards at an upper limit, and not always around the current point. Those are ordinary trials.
- **Scaling, limits and tolerances**, which decide more about a search than the slopes do.
- **When sheet-calc is needed.** Excel raises `Change` and `Calculate` during the search, so a macro can see each trial. The rule needs an exact meaning of "somebody listens": the desktop app always has an observer of its own, which mustn't count.

## 5. What is left out, and what would bring it back

| Part of the second version | Why it goes | It comes back if |
|---|---|---|
| A prepared model beside `WhatIf`, with its own slots, places, readers and ranges | Today's code gives the same bits, covers arrays, `INDIRECT` and tables, and is fast enough. The first attempt at such a model couldn't take the large real set-ups at all | the evaluator gets so fast that looking up cells is the larger part |
| `abilities()` of each plan | Two functions do observe more than they read, and two small repairs settle them (4.2). The one function in section 6 names what breaks fast-calc, and nothing more | more such functions turn up |
| Changing a few inputs, with due marks and early stops | Keeping the values of the trial before does most of it, in about 20 lines. Measured: 2 to 5 times faster for 20 to 200 inputs, nothing for few inputs. In one set-up it gave another answer, and why wasn't looked into | a search with many inputs is too slow |
| Remembering groups by input | For real set-ups no use was found. A table of 40 by 40 over a long chain would gain | real data tables turn out slow for this reason |
| Kinds of formulas worked out in advance (`Affine`, `Smooth`, `Bent`) | The tape sees what happens at the point, and `is_linear` covers the one use that needs more | a solver must know the shape of a model before it has tried it |
| Threads | One trial is too short to share, and searches wait for their answers | simulation or an evolutionary search is built. Trials are independent, so each worker takes some |
| Snapshot, workspaces, editions | The borrow in `with_fast_calc` does this | a search has to go on while the person edits |
| Calls in the C library, for now | Their shape is set (4.5). An interface that others build on should have been used once first | Goal Seek and one gradient search run on the Rust interface |

## 6. What each kind of formula allows

These rules are spread over the engine today and are hard to find again. From now on there is one table, here, and one function that says the same.

"Not answered" means that fast-calc gives a reason and no value. Goal Seek then uses sheet-calc and works all the same, and the What-if view shows that there is no result. Only formulas that follow from a changed cell matter. All others keep the value they show, whatever they call.

| The formula | Fast-calc | Slopes |
|---|---|---|
| Arithmetic, and functions with a rule | Yes | By rule |
| Sums over ranges | Yes | By sum |
| Any other built-in function that gives a number | Yes | By steps |
| `MAX`, `MIN`, `ABS`, `MEDIAN` | Yes | Yes. Doubtful at a tie |
| `IF`, `IFS`, `CHOOSE`, comparisons | Yes | Of the branch taken, with a warning. Doubtful exactly at the border |
| `ROUND`, `INT`, `CEILING`, `MOD` and the like | Yes | By steps, with a warning that it is flat between jumps |
| Lookups (`INDEX`, `MATCH`, `XLOOKUP`, `VLOOKUP`), `COUNTIF` | Yes | For the value that is returned. For the key, 0 or doubtful, with a warning |
| Text, logical or date in between | Yes | 0 through a text or logical, with a warning. A date is a number |
| An error such as `#N/A` | The error. It's a value | None |
| Arrays and spills | Yes, also when they change size | For each cell. None if the size changes with the step |
| `LET`, `LAMBDA`, `MAP`, `REDUCE` | Yes | By steps |
| `OFFSET`, `INDIRECT` | Yes, with the cells they reach in this trial | For the cells reached. Doubtful for the address |
| `NOW`, `TODAY` | Yes. The clock stands still during a search | Yes |
| `CELL`, `INFO`, `FORMULATEXT`, `SUBTOTAL`, `AGGREGATE` | Yes | By steps |
| `RAND`, `RANDBETWEEN`, `RANDARRAY` | With the numbers as shown now. Goal Seek uses sheet-calc instead | With those numbers held |
| `IRR`, `RATE`, `XIRR`, `YIELD` | Yes | By larger steps. Fewer digits are sure |
| D functions, `COUNTBLANK` | Yes, once repaired (4.2) | By steps |
| VBA or add-in function | Not answered. Sheet-calc runs it | None. Whole trials by sheet-calc |
| The same, declared free of side effects | Yes. It is called for each trial | By steps, so it is called twice more for each number it reads |
| Asynchronous add-in function | Not answered. It gives its value later, and fast-calc doesn't wait | None |
| `#` functions that may read other cells or act on Excel | Not answered | None |
| `RTD`; `WEBSERVICE` and `IMAGE` where the host can fetch | Not answered if the formula follows from the changed cell. Otherwise read as it stands | None |
| The same where the host has no such service, and the `CUBE` functions | The error that a calculation gives | None |
| A link to another workbook | The value the file holds. Goal Seek refuses it, as today | 0, it doesn't move |
| A data table that the inputs reach | Not answered | None |
| A circular reference | Not answered. In 4 of the 139 set-ups | None |
| A formula waiting for a calculation in manual mode | Calculated, as the judge would | Yes |
| Precision as displayed | Yes, rounded as the cells are | None |
| A formula with a function we don't have | No value from sheet-calc either. A search says which cell | None |

About 60 formulas of these kinds, 8 of them with functions we don't have, were run in both fast-calc and sheet-calc on master at `a3858d0d1`, with user functions also inside `IF`, `REDUCE` and the criterion of a D function. Random numbers differ, as they must. The only wrong answer was the D function with a declared function, now the fourth repair. `RTD`, `#` functions and web requests with a live source weren't run. What the table says of them follows from the code: once a host provides them, they are user functions like any other.

**One function in the code.** `CompiledPlan::allows(functions)` in calc-fml gives, for one formula, whether fast-calc can answer and how its slope is found, each with a reason. `FastCalc` asks it before it evaluates, `survey` before a search, and the view for its message. Circles, data tables and waiting cells depend on the workbook and not on the formula, so `FastCalc` adds those.

- **It is cautious.** A formula with a user function in a branch that isn't taken is not answered. Refusing only when the call is reached would let more searches use fast-calc, and can come later.
- **A test runs over every function in the catalogue.** Each must have an entry: rule, sum, steps, or a reason. A new function without one fails the test. Each that says "steps" is stepped once with ordinary arguments.
- **A test runs over every row of this table**, with fast-calc against sheet-calc.

**Questions that sound alike.** The engine also asks formulas and functions about other things. These stay as they are, and none of them says anything about fast-calc:

| In the code | What it answers |
|---|---|
| `allows_trials` (to be `allows_fast_calc`) | The same arguments always give the same value, and nothing else happens. **This is the only one that lets a function into fast-calc** |
| `max_parallel_calls`, `parallel_call_limit`, `thread_safe` | May several calls run at the same moment |
| `allows_concurrent_async` | May other cells calculate while a call waits |
| `permits_early_execution` | May it run before others in a full calculation |
| `reevaluation_policy`, `permits_reentry`, `cached_reads` | May a call be made again or within itself, and does it read values as they stand |
| `volatile` | Is it calculated each time. A volatile function can be fine in fast-calc, and a user function that isn't volatile usually isn't |
| `follows_from_reads` | May a result be kept without calculating it again |

An add-in's "thread safe" is the easiest to mistake. It says nothing about side effects, so it doesn't open fast-calc.

## 7. Order of work

| Step | Contents | Done when |
|---|---|---|
| 1 | The test (4.1), the repairs (4.2), and the one function that says what a formula allows, with its two tests (section 6) | The examples of the review and of section 6 are tests and pass. No difference in the real set-ups, with at least 5,000 values that moved |
| 2 | The new names, then Goal Seek on fast-calc (4.3, 4.4), with the search as it is | With fast-calc and with sheet-calc, and for both callers, the six searches make the same trials as today. The tests cover a goal behind a VBA or add-in function from the macro and from the dialog, a user function that must not be called, manual mode, a failure, events and Undo. The time is measured before and after in the five largest set-ups, from the first changing cell to the objective |
| 3 | Gradients (4.5): the tape, rules, sums and steps, forward and backward, `survey`, in Rust | Forward and backward agree. Known derivatives come out right. In the real set-ups every slope agrees with whole trials or is marked doubtful. A trial without a tape is as fast as before. A small gradient search, in the tests only, solves a few problems with a known answer |
| 4 | The search as Excel does it (4.6) | The questions are answered by Excel, and each rule holds for cases that didn't help to find it |
| 5 | A faster fast-calc (4.7) | Only when a real workbook asks for it |

Steps 1 to 3 need no Excel. Step 4 needs a few short runs of it. Step 3 doesn't depend on step 2, and step 4 on neither.

In the trial, gradients were about 250 lines, with its measuring code. They stand beside `FastCalc` in a file of their own. The evaluator itself gets two small additions: the note of the order in which formulas finish, and the one number that is moved.

## 8. Still open

1. **What should a search do while `RTD` or an asynchronous function is still waiting for its answer?** Today it ends with an error. What Excel does isn't recorded.
2. **Which worksheets get `Calculate`** after a search when formulas on several sheets follow from the changing cell? Our Excel runs had one sheet.
3. **The 4 set-ups with a circular reference** are large project models. Sheet-calc takes about 20 ms for each trial there.

## Appendix A. What was measured

On 29 December 2026, on a cloud machine with Intel processors, one thread for each run. The set-ups are the 139 different ones in our real workbooks. Each had four trials, all changing cells moved.

A second run, with seven trials and with checks on, asked whether any result moves at all. The table is over the 95 set-ups, in 49 workbooks, where one does. In 36 more no result follows from the changing cells. In them fast-calc costs almost nothing and sheet-calc 10 ms in the median, so earlier versions, which counted them in, made fast-calc look better than it is. The other 8 give no value to compare.

| Per trial | Median | Nine tenths below | Largest |
|---|---|---|---|
| Fast-calc | 22 µs | about 0.5 ms | 19 ms |
| Sheet-calc | 0.24 ms | 10 ms | 95 ms |

Preparing fast-calc once took 58 µs in the median and 31 ms at most, over all 139.

- **Same bits, first run**: 8,016 values asked, 7,964 the same, none different, 16 not answered by fast-calc, and 36 with no value from either.
- **Same bits, second run**, over 141 set-ups with their duplicates: 16,226 asked, 16,137 the same, none different, 28 not answered by fast-calc, 61 with no value from either.
- **Not covered**: inputs other than numbers, macros and add-ins, manual mode, a moving clock. Many of the workbooks are versions of one model.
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

### Gradients

Measured on 29 December 2026 in a copy of master at `a3858d0d1`, over the same 139 set-ups with all changing cells moved. The patch, the programs and the numbers are in the project files, `solver-design/gradients/`. In 94 of them some slope isn't 0.

- **Pairs of input and result**: 71,974. In 5,437 the slope isn't 0.
- **Against whole trials**, taking the best of three step sizes: 5,308 of them agree within 1E-5, and 97 more within 1E-4. In one of those looked at, the whole trials come closer to the tape as their step grows, so the difference is their own rounding. In another they settle 4E-5 away from it.
- **The other 32**: in 28 the input is a leftover such as 2.7E-16, and the step of the comparison was too small to see. The slope there is 1, as the tape says. The remaining 4 are marked doubtful, and are the condition described in 4.5.
- **Doubtful cells** were met in 10 set-ups. Before the test on curvature a sum of squares at its minimum was marked too, wrongly.
- **Forward and backward** agree in every pair.
- **Where the local slopes came from**: of 17,046 formulas, 7,923 by rules, 1,638 by sums, 7,462 by steps, and 23 had no value. 62 of the 94 set-ups needed no steps. No rule gave another value than the evaluator.
- **Time of the tape against one trial**: a quarter of the set-ups below 0.4, half below 0.9, three quarters below 2.2, the worst 18.
- **Chain of 1,000 formulas**: trial 2.6 ms, tape 1.2 ms, backward 0.07 ms.
- **Faults of the trial that the design settles**: its rule took one side at a tie of `MAX` and at `ABS` of 0. The rule must report these as doubtful.

## Appendix B. What Excel does

Excel 16.0.20729 on 28 December 2026, read from our own cells, user functions and events. All 37 cases are in the project files, `goal-seek-and-solver.tsv`.

**Goal Seek**

- An empty changing cell is tried as 0 first. With `=IF(ISBLANK(A1),1,A1)` and goal 1 it ends at 0.99943359375 after 23 trials, and the cell is no longer empty. On the way it tries 1, which meets the goal exactly, and goes on.
- With `=IF(A1=0,NA(),A1)` and goal 5 it goes on after the error. It ends without success after 83 trials and leaves 335544.32.
- With `=ROUND(A1,0)` and goal 2.5 it gives up after 101 trials and leaves -10,995,116,274.84.
- With `=A1*A1` and goal 2 it ends at 1.41421126252652 from 1, and at 1.41422448793773 from an empty cell.
- Each trial calculates what follows from the changing cell and nothing else: a user function that reads the cell, directly or through the goal, runs once in every trial, and one that reads another cell never runs. Under manual calculation the goal cell's function runs just as often.
- Writing a number that the cell already holds still calculates what follows from it.
- Nothing more is calculated after the last trial.
- `Calculate` is raised once for each trial, all after the search: each event already sees the final value. `Change` isn't raised.

**Solver**

- Each trial is written in the cells: `Change`, a calculation of what follows from it, `Calculate`. For a slope there are two `Change` events to one `Calculate`. The same under manual calculation.
- Slopes: one cell at a time, by 0.000001 × (1 + size). At 1 it tries 1.000002, and with central steps 0.999998 as well. At an upper limit of 2 it tries 1.999997. The other cells don't always stand at the current point.
- GRG took 66 calculations for a smooth function of two cells with forward steps and 38 with central ones; with a constraint 44 and 47. Another case took 28.
- Simplex LP took 10 for two cells: the origin, 8, 4 and 1 in both cells, the origin again, then 1 in one cell after the other, the start, and the answer twice.
- The last calculation is made with the values that stay. "Discard" writes the first values back, as one more change.
- Maximizing A1 up to 2 with `(1E16+A1)-1E16 <= 0` gives 2 with both methods, and the sheet itself shows the constraint as 0 there.

## Appendix C. The two reviews

### The third version, reviewed by Claude Fable on 29 December 2026

The verdict was: sound after the listed changes, no fundamental concern. Its examples in our engine were run again here with the same outcome, and the main lines of Excel's answers that it cites were read again.

| Finding | Subject | Now |
|---|---|---|
| 1 | Excel doesn't run every user function in each trial, as the third version said | Corrected (4.4, Appendix B). Ordinary calculation takes the place of a full one |
| 2 | Fast-calc answers `#NAME?` for a user function instead of giving no answer | Repaired first (4.2) |
| 3 | `COUNTBLANK` and `DCOUNT` give other numbers in fast-calc than in sheet-calc | Repaired first (4.2) |
| 4 | The two callers, the choice between the two calculations, and the end weren't defined | Defined (4.4). The rule on listeners is gone for Goal Seek |
| 5 | The four repairs of the search weren't rules, and a fifth difference was missing | A step of its own, which begins with Excel (4.6) |
| 6 | The evidence is narrower than 139 set-ups | Appendix A counts those that move. The conclusion holds |
| 7 | The test exists already | Extended (4.1) |
| 8, 9 | "Volatile" and "the judge" weren't exact | Defined (4.4, section 3) |
| 10 | The order could decide a value | The trap is written down, and the step waits (4.7) |
| 11, 12 | Slopes and the interface for searches come too early | The fourth version left them out. They are back because the rules on what breaks them are best settled together with fast-calc (4.5, section 6). The Solver itself stays in its own spec |
| 13 | Infinite numbers, links, what "ten times faster" measures | Settled (4.4, section 7) |

### The first version, reviewed by GPT-6.3 Astra on 28 December 2026

| Finding | Subject | Now |
|---|---|---|
| F1 | `COUNTBLANK` and `DCOUNT` notice rows outside their ranges | Excel does the same. Fast-calc doesn't yet, and is repaired (4.2) |
| F2 to F5, F7, F16, F22 | Arrays, values out of date, computed reads of tables, precision as displayed | Repaired in `data_table.rs`, with tests |
| F6 | Changes of inner cells of an array | Nothing stops early any more, so it can't arise |
| F8 | Random runs | Simulation isn't built. Goal Seek uses sheet-calc (4.4) |
| F9 | User functions and the order of trials | They don't run in fast-calc (4.2) |
| F10 | Goal Seek's first trial | Excel writes 0. The second version had this wrong (4.6) |
| F11 to F14 | Kinds, calculus, borders, responses | Left out |
| F15 | Running totals | Left out |
| F17 | Affected and order are two questions | The order would be a hint and decide nothing (4.7) |
| F18 to F20 | Marks, skipped steps, unclean groups | Left out |
| F21 | The comparison at the start | Replaced by the test on real workbooks |
| F23 | Blank values on the plain route | That route gives way for a blank, as in a recalculation |
| F24 | A stop in the middle | `HostState::trials` stops between trials only, and answers those that are done |
| F25 | Memory, and two forms of a value | One list for each set of changed cells; `CalcValue` throughout |
