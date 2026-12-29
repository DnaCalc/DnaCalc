# Fast-calc for Goal Seek, Solver and What-if: implementation spec

Status: fourth version, 29 December 2026. Only the first repair in 4.2 is built. It takes in an independent review of the third version, which found no fundamental concern and five substantial faults, nearly all in the part on Goal Seek. Appendix C lists them.

Code references are to DnaCalc master at `84cf366a3`. Appendix A has the measurements, Appendix B what Excel does.

## 1. The decision

Goal Seek, the Solver and the What-if view all ask one question: what would these results be if these inputs held these values? The engine already answers it. `Trials::values` in `calc-engine/src/data_table.rs` evaluates again only the formulas behind the changed cells, through the ordinary evaluator, and writes nothing.

**The words used here:**

- A **trial** is one set of input values that is tried, whichever way its results are worked out. Goal Seek makes one trial after another.
- **Fast-calc** works out a trial on the side. It evaluates only the formulas behind the changed cells, writes nothing, raises no events and calls no VBA or add-in function. This is the code above, called `Trials` today.
- **Sheet-calc** works out a trial in the cells: it writes the values and recalculates the workbook as usual. Excel does it this way.

In the real Solver set-ups we have, fast-calc never gave a value that differs from sheet-calc. It is also fast enough: 22 µs for a trial in the median. So:

- **We build no second model.** Today's fast-calc code stays the only one. Every gain in the engine's speed is then a gain for searches too.
- **Three faults in today's fast-calc are repaired first.** The review reproduced them outside those set-ups (4.2). The first is already repaired.
- **Goal Seek moves onto fast-calc**, and uses sheet-calc where fast-calc can't answer.
- **Its search is corrected separately**, because that needs new answers from Excel.
- **The Solver gets its own spec.** This one only leaves it a good place to stand.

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

### 4.2 Three repairs to today's fast-calc

The What-if view and data tables use this code already, so these are worth making whatever becomes of the rest.

| Fast-calc today | Example | Repair |
|---|---|---|
| A formula with a VBA or add-in function gives `#NAME?`, which other formulas then turn into ordinary numbers | With 2 in A1, `=IFERROR(AddFunc(A1),-7)`: fast-calc -7, sheet-calc 4002 | `WhatIf::evaluate` refuses a formula with such calls, as `recalc.rs` does when it has no functions. Done in `f840780d4`. A function that declares itself free of side effects is let in |
| `COUNTBLANK` gets no answer to "do these rows hold a cell", and leaves out Excel's extra count of whole blocks | A1 and A5000 filled, `=COUNTBLANK(A1:C100)`: fast-calc 299, sheet-calc 335 | `WhatIfReader` answers `rows_hold_a_cell` as the ordinary reader does, with the changed cells added |
| `DCOUNT` and its family see the last used row without the changed cells | A criterion that reads H30, with -1 in it: fast-calc 3, sheet-calc 29 | `last_used_row` takes in the changed cells, as `is_formula` beside it does |

A data table over such a function still shows `#NAME?`, as before. What it should show is Excel's to say, and is asked with the other questions in 4.5.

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

### 4.5 The search as Excel does it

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

### 4.6 A faster fast-calc, later

It is fast enough for Goal Seek and for the view as built. So this waits until a real workbook is slow. The order below is the order of preference:

1. **The route for plain values.** `WhatIf` takes the short route for formulas over numbers and not the one for texts, logicals and dates (`over_plain_values`), which the ordinary recalculation has. It would get it on the same conditions. Gain: 5 to 25% where a model has many texts and logicals.
2. **A flat store.** The affected formulas are already a sorted list, so a formula's position in it can take the place of the map.
3. **An order that is only a hint.** The first trial notes the order in which formulas were finished, and later trials run through it first. This and the store made a chain of 1,000 formulas 4.4 times faster and the largest set-up a quarter faster. It has a trap: if a read is refused or a kept value is read while running ahead, formulas already worked out may rest on it. That trial must then be worked out as today, not only the one formula.

Data tables use the same code, so each of these passes the repository's gate for performance changes and leaves every data table in the corpus as it is.

In real workbooks the time goes into evaluating formulas. Work on the evaluator helps fast-calc more than any of this, and helps everything else as well.

### 4.7 What the Solver's spec takes over

The Solver stays greyed out. Its spec will settle these, and Appendix B has what we know of each:

- **Slopes by steps**, with Excel's step of 0.000001 × (1 + the size of the input), and backwards at an upper limit. Excel doesn't always take them around the current point.
- **When sheet-calc is needed.** Excel raises `Change` and `Calculate` during the search, so a macro can see each trial. The rule needs an exact meaning of "somebody listens": the desktop app always has an observer of its own, which mustn't count.
- **The numerical derivatives the engine offers to others**, in Rust and in the C library, once the Solver has used them.

## 5. What is left out, and what would bring it back

| Part of the second version | Why it goes | It comes back if |
|---|---|---|
| A prepared model beside `WhatIf`, with its own slots, places, readers and ranges | Today's code gives the same bits, covers arrays, `INDIRECT` and tables, and is fast enough. The first attempt at such a model couldn't take the large real set-ups at all | the evaluator gets so fast that looking up cells is the larger part |
| `abilities()` of each plan | Two functions do observe more than they read, and two small repairs settle them (4.2) | more such functions turn up |
| Changing a few inputs, with due marks and early stops | Keeping the values of the trial before does most of it, in about 20 lines. Measured: 2 to 5 times faster for 20 to 200 inputs, nothing for few inputs. In one set-up it gave another answer, and why wasn't looked into | a search with many inputs is too slow |
| Remembering groups by input | For real set-ups no use was found. A table of 40 by 40 over a long chain would gain | real data tables turn out slow for this reason |
| Slopes by calculus, backward pass, kinds of formulas | With 200 inputs at most, steps are enough, and they are what Excel's Solver sees | set-ups with thousands of inputs matter, or a solver of our own needs exact slopes |
| Threads | One trial is too short to share, and searches wait for their answers | simulation or an evolutionary search is built. Trials are independent, so each worker takes some |
| Snapshot, workspaces, editions | The borrow in `with_fast_calc` does this | a search has to go on while the person edits |
| Calls in the C library | Nobody needs them before the search works | a program asks for fast-calc or slopes |

## 6. What a caller gets when fast-calc can't answer

"Not answered" means that fast-calc gives a reason and no value. Goal Seek then uses sheet-calc and works all the same. The What-if view shows that there is no result.

| The result depends on | Fast-calc |
|---|---|
| An error such as `#N/A` | The error. It's a value |
| A circular reference | Not answered. In 4 of the 139 set-ups |
| A data table that the inputs reach | Not answered |
| A VBA or add-in function | Not answered, unless the function declares itself free of side effects. In Goal Seek the function runs, through sheet-calc |
| An `RTD` formula that itself follows from the changed cell | Not answered. An `RTD` value that doesn't follow from the cell is read as it stands |
| A formula that no calculation of ours can work out, such as one with an unknown function | No value from sheet-calc either. A search says which cell |
| A formula waiting for a calculation in manual mode | Calculated, as the judge would |
| A link to another workbook | The value the file holds. Goal Seek refuses it, as today |
| Random numbers | The numbers as shown now. Goal Seek uses sheet-calc instead |

## 7. Order of work

| Step | Contents | Done when |
|---|---|---|
| 1 | The test (4.1), then the three repairs (4.2) | The review's examples are tests and pass. No difference in the real set-ups, with at least 5,000 values that moved |
| 2 | The new names, then Goal Seek on fast-calc (4.3, 4.4), with the search as it is | With fast-calc and with sheet-calc, and for both callers, the six searches make the same trials as today. The tests cover a goal behind a VBA or add-in function from the macro and from the dialog, a user function that must not be called, manual mode, a failure, events and Undo. The time is measured before and after in the five largest set-ups, from the first changing cell to the objective |
| 3 | The search as Excel does it (4.5) | The questions are answered by Excel, and each rule holds for cases that didn't help to find it |
| 4 | A faster fast-calc (4.6) | Only when a real workbook asks for it |

Steps 1 and 2 need no Excel. Step 3 needs a few short runs of it.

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
| 5 | The four repairs of the search weren't rules, and a fifth difference was missing | A step of its own, which begins with Excel (4.5) |
| 6 | The evidence is narrower than 139 set-ups | Appendix A counts those that move. The conclusion holds |
| 7 | The test exists already | Extended (4.1) |
| 8, 9 | "Volatile" and "the judge" weren't exact | Defined (4.4, section 3) |
| 10 | The order could decide a value | The trap is written down, and the step waits (4.6) |
| 11, 12 | Slopes and the interface for searches come too early | Left to the Solver's spec (4.7) |
| 13 | Infinite numbers, links, what "ten times faster" measures | Settled (4.4, section 7) |

### The first version, reviewed by GPT-6.3 Astra on 28 December 2026

| Finding | Subject | Now |
|---|---|---|
| F1 | `COUNTBLANK` and `DCOUNT` notice rows outside their ranges | Excel does the same. Fast-calc doesn't yet, and is repaired (4.2) |
| F2 to F5, F7, F16, F22 | Arrays, values out of date, computed reads of tables, precision as displayed | Repaired in `data_table.rs`, with tests |
| F6 | Changes of inner cells of an array | Nothing stops early any more, so it can't arise |
| F8 | Random runs | Simulation isn't built. Goal Seek uses sheet-calc (4.4) |
| F9 | User functions and the order of trials | They don't run in fast-calc (4.2) |
| F10 | Goal Seek's first trial | Excel writes 0. The second version had this wrong (4.5) |
| F11 to F14 | Kinds, calculus, borders, responses | Left out |
| F15 | Running totals | Left out |
| F17 | Affected and order are two questions | The order would be a hint and decide nothing (4.6) |
| F18 to F20 | Marks, skipped steps, unclean groups | Left out |
| F21 | The comparison at the start | Replaced by the test on real workbooks |
| F23 | Blank values on the plain route | That route gives way for a blank, as in a recalculation |
| F24 | A stop in the middle | `HostState::trials` stops between trials only, and answers those that are done |
| F25 | Memory, and two forms of a value | One list for each set of changed cells; `CalcValue` throughout |
