# Fast-calc and gradients: implementation spec

This spec describes how DNA Calc's engine answers "what would these results be if these inputs held these values?", how it gives the slopes of those results, and how Goal Seek uses both. The Solver has its own document, [SOLVER.md](SOLVER.md), and builds on this one.

Status, 29 December 2026: sections 2 to 5.4, 6 and 7.1 to 7.3 are built, for Rust, macros and the views. Section 8.1 lists what isn't built yet.

## 1. Scope and words

Goal Seek, the Solver, data tables and the What-if view all try values in cells and look at results. The engine serves them with one mechanism:

- A **trial** is one set of input values that is tried, whichever way its results are worked out. Goal Seek makes one trial after another.
- **Fast-calc** works out a trial on the side. It evaluates only the formulas that follow from the changed cells, through the ordinary evaluator. It writes nothing and raises no events. It calls VBA and add-in functions and watches what they do: one that does more than work out a value from its arguments ends fast-calc (5.3).
- **Sheet-calc** works out a trial in the cells. It writes the values and recalculates the workbook as usual, as Excel does.
- A **slope** says how much a result changes for a small change of one input. A **gradient** is a row of slopes: of one result for all inputs. **Forward** works from an input to all results, **backward** from a result to all inputs.

A search uses fast-calc wherever it can answer, and sheet-calc where it can't. Section 5 says which formulas decide that.

Not part of this spec: the Solver's methods, simulation, and searches that go on while the person edits the workbook.

## 2. Requirements

1. **Same bits.** Fast-calc gives the value, type and error that the judge gives.
2. **Refuse, don't guess.** Where that can't be promised, the answer is a reason that names what stands in the way.
3. **Every value a cell can hold.** Section 2.1 lists them. Only slopes are plain numbers.
4. **Nothing is touched.** No result, tick, event or view changes, and no macro runs.
5. **One evaluator.** Values come from the evaluator that calculates the sheet, so every gain in its speed is a gain here too.
6. **The way is visible.** Before a search and after it, a person and a program can see whether fast-calc is used, and if not, which cell prevents it and why (5.4).
7. **A slope is never passed off.** An answer says whether a slope is exact, stepped, doubtful or absent.

**The judge** is sheet-calc, done with care: a program stores the same values in a copy with `CellEdit::Set` and then calculates everything that waits, with the same clock and the same random numbers. It isn't a person typing: the text `5` stays a text, and a cell's number format changes nothing. It also calculates in manual mode, where typing alone would not.

### 2.1 Which values

The type universe is the **core** of `CalcValue` (`CoreValue` in calc-value), as far as one cell can hold it. That is five types:

| Type | As an input | As a result | Slope |
|---|---|---|---|
| Number | Yes. It must be finite. -0 and numbers too small for full precision become 0, as when Excel writes a cell | Yes. A date, a percentage or an amount of money is a number with a format | Yes |
| Text | Yes, up to 32,767 UTF-16 units. `5` as a text stays a text, and an empty text isn't an empty cell | Yes | None |
| Logical | Yes. TRUE isn't 1 | Yes | None |
| Error | Yes, each one that a cell can hold as a constant, such as `#N/A`. `#BUSY!` is refused, because no cell can hold it as a constant | Yes, each of the 14 | None |
| Empty | Yes. The cell is empty, so `ISBLANK` is TRUE | Only for a cell without a formula. A formula that reads an empty cell gives 0 | None |

The other three core types belong to the type universe too, but stay inside the calculation. They pass between functions and are not the value of one cell:

| Type | What happens |
|---|---|
| Array | Free inside the calculation. At the interface it is refused as an input and never given as a result: there, an array is its cells (2.2) |
| Reference | Refused as an input. No cell shows one |
| Missing | Refused as an input. It is an argument left out, and exists only inside a call |

**Rich values are outside.** A `CalcValue` can carry more than its core: a function (`LAMBDA`), a picture, a cube member. Asked for as a result, it gives its core alone, which is what Excel shows a program that reads the cell: `#CALC!`, `#VALUE!` and the member's text. As an input it is refused, so that nothing is lost in silence. Between formulas it stays whole, because a formula can call a `LAMBDA` in another cell, and the results must have the right bits.

**Beyond the largest number.** Excel has one number that no program can read as such, the rounding overflow. As a result it is an obstacle with that reason.

**Numbers are continuous unless told otherwise, and everything else is discrete.** An input that isn't a number at the present point has no slope, whatever it may become. `Domain` (6.4) says what else an input may be, and `changes` (6.5) says what happens then. That includes a change of type: one input can be the number 0, the text "none" and empty in turn.

**Two values are the same** if type and content are: numbers bit by bit, texts unit by unit, so "North" and "north" differ.

**At each interface:**

| Interface | How a value looks | What is refused |
|---|---|---|
| Rust | `CalcValue`. `cell_value(&CalcValue) -> Result<CalcValue, Obstacle>` is the one check at the door, for inputs and for the values in a `Domain` | Everything outside the five types |
| C library | `dna_value` with `DNA_NUMBER`, `DNA_TEXT`, `DNA_BOOL`, `DNA_ERROR`, `DNA_EMPTY` | `DNA_ARRAY`, `DNA_RANGE`, `DNA_MISSING`, and the kinds of the object model (`DNA_INTEGER`, `DNA_DATE`, `DNA_CURRENCY`, `DNA_OBJECT`) |
| The view | `RawValue`: `Number` by its bits, `Text`, `Logical`, `Error`, `Blank` | `Other` |

A refused input is refused before the first trial, with the cell and the type. An answer is always one of the five types or an obstacle.

### 2.2 Arrays

An array is a full member of the type universe. Formulas take arrays, hand them on and spill them, and fast-calc evaluates all of that as an ordinary calculation does. The interface for trials, slopes and solvers speaks of cells only.

**Where arrays occur.** Of the 518 functions in the catalogue, 33 are listed as giving an array. About 200 take a whole range or array. Most of the others take single values and are worked out for each element when given an array.

| Kind | Examples | Slope of each result cell |
|---|---|---|
| Element by element | `A1:A9*B1:B9`, `SQRT(A1:A9)`, `IF` over a range, `MAP` | For the elements it was made from |
| Moves values | `TRANSPOSE`, `VSTACK`, `TAKE`, `INDEX` of a row, `WRAPROWS`, `XLOOKUP` of a row | 1 for the cell the value came from |
| Moves values by their size | `SORT`, `SORTBY`, `FILTER`, `UNIQUE` | The same as long as order and choice stay. Doubtful at a tie or at the border of the condition |
| Mixes values | `MMULT`, `MINVERSE`, `LINEST`, `TREND`, `GROWTH`, `SCAN`, `BYROW`, `GROUPBY` | For every cell it read |
| Many to one | `SUM`, `SUMPRODUCT`, `MDETERM`, `REDUCE`, `FORECAST.ETS` | An ordinary slope |
| Counts or makes text | `FREQUENCY`, `MODE.MULT`, `TEXTSPLIT` | 0 or none |
| Size from a value | `SEQUENCE(A1)`, `DROP(A1:B9,A2)`, `FILTER` | None for the size, which is a whole number. The values have slopes while the size stays |

**At the interface an array is its cells:**

- **Inputs.** To change a range, name its cells. Each has its own value, type and `Domain`. A cell filled by a spill isn't an input, because its value belongs to the formula.
- **Results.** Each cell of a spill is a result of its own, with its own value and slopes. The slopes of an array are therefore the ordinary table of result cells by input cells, and no slope is itself an array.
- **Size.** The list of cells is fixed when the search begins, and a spill can grow or shrink from trial to trial. A cell that the spill no longer reaches is empty. A cell that wasn't named isn't reported, so a caller names the largest range it expects, or a cell that sums the spill (`=SUM(H1#)`) or counts it (`=ROWS(H1#)`).
- **A blocked spill** gives `#SPILL!` in its first cell and leaves the others empty, as in the sheet.
- **An array held in one cell**, as `GROUPBY` can give, shows its first value, and that is the result.

**Why cells and not arrays.** Solvers work with a list of numbers, whatever shape it has in the sheet, and so does Excel's Solver: a range of changing cells or constraints means its cells. With arrays at the interface, every caller would have to deal with shapes that change between trials. A helper in the library turns a range into its cells, row by row.

## 3. Uses and sizes

Times are for the Solver set-ups found in real workbooks, on one thread. "Excel" marks numbers of trials that we counted in Excel. The others are assumptions.

| Scenario | What changes between trials | Trials | Results read | Fast-calc for all of them, median and worst workbook |
|---|---|---|---|---|
| Goal Seek | one number | 1 to 101 (Excel) | 1 | 2 ms and 1.9 s |
| Solver, GRG | all changing cells along a line; one at a time for slopes | 28 to 66 for 2 cells (Excel) | objective and constraints | 1 ms and 1.2 s |
| Solver, Simplex LP | a few points, then one cell after the other | 10 for 2 cells (Excel) | the same | under 1 ms and 0.2 s |
| Solver, Evolutionary | any | 10,000 (assumed) | the same | 0.2 s and 3 minutes |
| What-if, a mark is dragged | one input, any type | 1 per picture | a few | immediate, and 19 ms |
| What-if, curves | one input at a time | about 150 (assumed: 10 inputs, 15 points) | a few | 3 ms and 2.8 s |
| Data table | one or two inputs | one per cell, in a recalculation | 1 | part of the recalculation |
| Simulation (not built) | all uncertain inputs | 10,000 (assumed) | a few | 0.2 s and 3 minutes |

- **The sizes are small.** The set-ups have 2 changing cells in the median and 200 at most.
- **Fast-calc is about ten times faster than sheet-calc**: 22 µs against 0.24 ms for a trial in the median, 19 ms against 95 ms in the slowest set-up.
- **Three uses can take more than two seconds**, and only in the largest workbooks: curves, an evolutionary search and simulation.
- **A search can meet every type.** A changing cell is a number in Goal Seek and the Solver. In the What-if view it can be a text, a logical or blank. Results can be any value in all of them.

## 4. Fast-calc

`FastCalc` in `calc-engine/src/data_table/fast_calc.rs` finds the formulas that follow from the changed cells, keeps that list for each set of changed cells, and evaluates them on demand. Data tables use the same code.

```rust
impl HostState {
    /// One question: the values of `results` for each of `trials`.
    pub fn fast_calc(&self, trials: impl IntoIterator<Item = Vec<(CellKey, CalcValue)>>, results: &[CellKey],
        enough: impl FnMut() -> bool) -> Result<Vec<Vec<Result<CalcValue, Obstacle>>>, String>;
    /// Many questions about the workbook as it stands. The borrow keeps it from changing meanwhile.
    pub fn with_fast_calc<T>(&self, search: impl FnOnce(&FastCalc<'_>) -> T) -> Result<T, String>;
}
```

- **Preparing costs 58 µs in the median and 31 ms at most.** A search therefore uses `with_fast_calc` and pays it once. `fast_calc` is a few lines over it.
- **`enough` is asked after each trial.** A caller can stop between trials and keeps the answers so far.
- **The clock and the random numbers stand still** for as long as fast-calc is open.
- **What the formula observes is what the judge would show it.** This includes more than the cells it reads: `COUNTBLANK` counts whole blocks of rows that hold any cell, and the D functions depend on the last used row. Both see the changed cells.
- **An answer is a value or an obstacle.** An obstacle names the cell, the function if there is one, and the reason (5.4).

## 5. What each kind of formula allows

"Not answered" means that fast-calc gives an obstacle and no value. Goal Seek then uses sheet-calc and works all the same, and the What-if view shows that there is no result. Only formulas that follow from a changed cell matter. All others keep the value they show, whatever they call.

| The formula | Fast-calc | Slopes |
|---|---|---|
| Arithmetic, and functions with a rule | Yes | By rule |
| Sums over ranges | Yes | By sum |
| Any other built-in function that gives a number | Yes | By steps |
| `MAX`, `MIN`, `ABS`, `MEDIAN` | Yes | Yes. Doubtful at a tie |
| `IF`, `IFS`, `CHOOSE`, comparisons | Yes | Of the branch taken, with a warning. Doubtful exactly at the border |
| `ROUND`, `INT`, `CEILING`, `MOD`, and what uses whole days or whole numbers: `YEAR`, `DAYS`, `FACT` | Yes | By steps, with a warning that it is flat between jumps |
| Lookups (`INDEX`, `MATCH`, `XLOOKUP`, `VLOOKUP`), `COUNTIF` | Yes | For the value that is returned. For the key, 0 or doubtful, with a warning |
| Text, logical or date in between | Yes | 0 through a text or logical, with a warning. A date is a number |
| An error such as `#N/A` | The error. It's a value | None |
| Arrays and spills (2.2) | Yes, also when they change size | For each cell. None if the size changes with the step |
| `LET`, `LAMBDA`, `MAP`, `REDUCE` | Yes | By steps |
| `OFFSET`, `INDIRECT` | Yes, with the cells they reach in this trial | For the cells reached. Doubtful for the address |
| `NOW`, `TODAY` | Yes. The clock stands still during a search | Yes |
| `CELL`, `INFO`, `FORMULATEXT`, `SUBTOTAL`, `AGGREGATE` | Yes | By steps |
| `RAND`, `RANDBETWEEN`, `RANDARRAY` | With the numbers as shown now. Goal Seek uses sheet-calc instead | With those numbers held |
| `IRR`, `RATE`, `XIRR`, `YIELD` | Yes | By larger steps. Fewer digits are sure |
| D functions, `COUNTBLANK` | Yes | By steps |
| VBA or add-in function that only uses its arguments | Yes. It is called for each trial, as sheet-calc would (5.3) | By steps, so it is called two or three times more for each number it reads |
| VBA or add-in function that does anything else: volatile, `RTD`, reads other cells | Not answered. Sheet-calc runs it (5.3) | None. Whole trials by sheet-calc |
| Asynchronous add-in function | Not answered. It gives its value later, and fast-calc doesn't wait | None |
| `#` functions that may read other cells or act on Excel | Not answered | None |
| `RTD`; `WEBSERVICE` and `IMAGE` where the host can fetch | Not answered if the formula follows from the changed cell. Otherwise read as it stands | None |
| The same where the host has no such service, and the `CUBE` functions | The error that a calculation gives | None |
| A link to another workbook | The value the file holds. Goal Seek refuses it | 0, it doesn't move |
| A data table that the inputs reach | Not answered | None |
| A circular reference | Not answered. In 4 of the 139 set-ups | None |
| A formula waiting for a calculation in manual mode | Calculated, as the judge would | Yes |
| Precision as displayed | Yes, rounded as the cells are | None |
| A formula with a function we don't have | No value from sheet-calc either. A search says which cell | None |

### 5.1 The one function that decides

`CompiledPlan::allows(functions)` in calc-fml says for one formula what stands in the way of fast-calc or is worth a remark, each with a reason. `FormulaInstance::slope_source` beside it says how its slope is found. `FastCalc` asks it before it evaluates, `survey` before a search, and the view for its message. Circles, data tables and waiting cells depend on the workbook and not on the formula, so `FastCalc` adds those.

- **For user functions it can only say "probably".** What they do shows when they run (5.3).
- **Once a host provides them**, `RTD`, `WEBSERVICE` and `IMAGE` are live data, and the same rule covers them.
- **A criterion of a D function is a formula too.** The functions it calls count as called by the D function.
- **What needs no entry is allowed and stepped.** Every function runs in the ordinary evaluator, so only those with something special are listed.
- **Data tables keep a stricter rule.** They run as part of the calculation, where nobody can be told a reason, so they call only functions that promise to use their arguments alone (`UserFunction::uses_only_arguments`).

### 5.2 Questions that sound alike

The engine asks formulas and functions about other things too. None of these decides about fast-calc, except the first:

| In the code | What it answers |
|---|---|
| The watch of 5.3 | Did this call do anything but work out a value from its arguments. **This is the only one that decides about fast-calc** |
| `max_parallel_calls`, `parallel_call_limit`, `thread_safe` | May several calls run at the same moment |
| `allows_concurrent_async` | May other cells calculate while a call waits |
| `permits_early_execution` | May it run before others in a full calculation |
| `reevaluation_policy`, `permits_reentry`, `cached_reads` | May a call be made again or within itself, and does it read values as they stand |
| `volatile` | Is it calculated each time. A built-in volatile function such as `OFFSET` can be fine in fast-calc. A volatile user function isn't, because what it depends on is hidden |
| `follows_from_reads` | May a result be kept without calculating it again |

An add-in's "thread safe" is the easiest to mistake. It says nothing about what the function reads, so it doesn't matter here.

### 5.3 VBA and add-in functions

A user function doesn't say what it does. Its registration tells a little, and the rest shows only while it runs: it can make itself volatile in one call and not in the next, use `RTD`, or read cells that aren't its arguments. So fast-calc calls it and watches. Anything out of the ordinary ends fast-calc, with the reason.

**What is assumed.** A function that did nothing out of the ordinary is taken to depend on its arguments alone. That is Excel's own assumption: it doesn't calculate such a function again until an argument changes. A file, a server or a static variable that it uses is hidden from Excel too.

**Three moments:**

1. **Before a search, from the registration.** Never tried: an asynchronous function, and one registered with `#` that gets a reference in an `R` or `U` argument, because Excel treats that call as volatile.
2. **Before a search, from the last ordinary calculation.** The engine keeps for each formula whether its functions made it volatile, which `RTD` topics they read and which cells. If the last run was out of the ordinary, the survey says so without calling anything, and a search begins with sheet-calc.
3. **During a trial.** Every call is watched, because other arguments can lead the function another way.

**What counts as out of the ordinary:**

| The function | Seen by | Why it ends fast-calc |
|---|---|---|
| Makes itself volatile, with `Application.Volatile` or `xlfVolatile` | `set_volatile` | It depends on something that nobody sees. Making itself not volatile is ordinary |
| Reads `RTD`, itself or through a wrapper | `read_topic`, `rtd_value` | The value comes from outside and can change at any moment |
| Reads a cell that isn't among its arguments | `values_of`, `read_reference` and the object model | In an ordinary calculation this can change the order of calculation, and the cell itself isn't recorded as an argument |
| Asks for the active sheet, the selection or facts about the workbook | `user_view`, `information` | The answer depends on what the person is looking at |
| Uses Excel's object model beyond its arguments, from VBA or through COM | The object model, which knows that a function is running | Anything can happen there |
| Tries to change the workbook or runs a command | The same places | It is meant for the sheet |
| Isn't finished when it returns | `Awaiting` | It gives its value later |

**What is ordinary**: reading the arguments, also as a range and also where they hold trial values; asking for its own address; calling worksheet functions or other user functions, which are watched too; giving an array or an error; ending with an error.

**What happens then.** The value of that call is thrown away, also inside `IFERROR`, and the answer is an obstacle with the cell, the function and what it did. Goal Seek begins again with sheet-calc. The function has then been called a few times more than in Excel, which promises no number of calls.

**How often it is called.** In a trial once for each formula that calls it, as sheet-calc does. Excel's Goal Seek does the same. Slopes by steps need two more calls for each number that the function reads, so a search that uses slopes asks the survey first whether the path goes through user functions, and says so.

**Volatile functions beside the path.** If a result follows from a volatile user function that no input reaches, sheet-calc runs it for each trial and its value can change. Fast-calc would keep the old value, so this too is an obstacle.

**The macro setting holds.** Where macros are off, the call gives `#NAME?`, as in the sheet. The Goal Seek dialog works on the live workbook here, because fast-calc writes nothing. Its copy, which has no user functions, isn't needed for it.

Extra calls are ordinary. Excel makes them too: while a person fills in Function Arguments, presses F9 on a part of a formula, or replaces text in formulas. A function that must run exactly once, such as one that makes a payment, doesn't belong in a cell. Section 5.5 says how a function can hold back, and how a person can.

### 5.4 Telling a person which way it goes

A search gives the same results by fast-calc and by sheet-calc, but the second can take many times as long. One new cell between the inputs and the result is enough to change the way. So the engine answers the question "does this allow fast-calc, and if not, why?" before a search, for any inputs and results. It calls no user function and changes nothing to do so.

```rust
impl FastCalc<'_> {
    pub fn survey(&self, inputs: &[CellKey], results: &[CellKey]) -> Survey;
}

pub struct Survey {
    pub obstacles: Vec<Obstacle>,   // empty: fast-calc can answer. At most 100, in the order of calculation
    pub more: usize,                // how many are left out
    pub remarks: Vec<Obstacle>,     // these don't prevent fast-calc, but matter to some searches
    pub work: Work,                 // what one trial works out again
}

pub struct Obstacle {
    pub at: CellKey,                // the cell with the formula that prevents it, not the result
    pub function: Option<String>,   // as it is written in the formula
    pub why: Why,
    pub results: Vec<usize>,        // which of the results follow from it
}

pub struct Work {
    pub formulas: usize, pub cells_read: u64,
    pub largest: Vec<(CellKey, u64)>,   // the formulas that read the most cells
    pub calls: usize,                   // of user functions
    pub slopes: SlopeSources,           // how many formulas by rule, by sum, by steps and without a slope
}
```

- **Which formulas count.** Those that follow from an input and that a result follows from. A formula beside that path is no obstacle. Without inputs, every formula that the results follow from counts. This is how one asks about a single formula or a whole calculation.
- **All obstacles, not only the first.** A person who removes one sees at once whether another is left.
- **An address that is worked out** (`OFFSET`, `INDIRECT`) can lead to other cells in a later trial. The survey follows it as it stands now and adds a remark. If a trial then meets an obstacle, its answer carries it.
- **User functions.** The survey says what is known from the registration and the last calculation (5.3). A function that has behaved so far gets a remark, because a trial may still show otherwise.
- **For one moment.** A survey holds for the workbook as it stands. After an edit or a calculation it is asked again.

**The reasons.** A program gets the code, and a person gets the sentence. The sentences are written in one place, so every view says the same.

| Code | What a person reads, for a cell F20 | What helps |
|---|---|---|
| `Volatile` | F20 calls GetPrice, which makes itself volatile | Remove `Application.Volatile` if the function doesn't need it |
| `ReadsOtherCells` | F20 calls GetPrice, which reads B7. B7 isn't one of its arguments | Pass B7 as an argument |
| `AsksTheWorkbook` | F20 calls GetPrice, which asks for the active sheet or uses other parts of the workbook | Pass what it needs as arguments |
| `HeldBack` | F20 calls GetPrice, which asks not to be called now: it asks the bank | What the function says |
| `Asynchronous` | F20 waits for GetPrice, which answers later | Enter its last value |
| `NotCalled` | F20 calls GetPrice, which isn't called at the moment | Begin to explore, or go on (5.5) |
| `UnlikeTheSheet` | F20 shows another value than GetPrice gives here for the same cells | Remark: Calculate it anyway (5.5) |
| `UserFunction` | F20 calls GetPrice, a macro or add-in function | Remark: it is called in each trial, and no trouble is known |
| `LiveData` | F20 gets live data with RTD, or calls GetPrice, which does | Enter its last value, if it needn't follow the inputs |
| `DataTable` | F20 belongs to a data table that the inputs change | Read the formula that the table repeats, not the table |
| `Circular` | F20 is part of a circular reference with F21 and F22 | Remove the circle |
| `Unavailable` | F20 uses a function that DNA Calc doesn't have | None. Sheet-calc has no value either |
| `NotCalculated` | F20 is not calculated yet | Calculate the workbook |
| `NotAnInput` | A1 can't hold an array | Give one of the values of 2.1 |
| `NoSlope` | F20 gives a text, so it has no slope | Only for slopes: search without them |
| `LinkedWorkbook` | F20 reads another workbook | Remark: it keeps its value |
| `Random` | F20 draws random numbers | Remark: fast-calc holds them still, and Goal Seek therefore uses sheet-calc |
| `WorkedOutAddress` | F20 works out the address it reads | Remark: another trial may lead elsewhere |
| `PrecisionAsDisplayed` | The workbook calculates with the precision displayed | Remark: no slopes |

**Each search decides for itself.** The survey gives facts. Goal Seek turns them into a way with the rules in 7.2, and so does each method of the Solver. A search without slopes can be fast while one that needs them isn't. The search says which way it took:

```rust
pub struct SearchReport { pub way: Way, pub because: Option<Obstacle>, pub trials: usize, pub survey: Survey }
pub enum Way { FastCalc, SheetCalc, BeganFastThenSheet }
```

**Why it was fast yesterday and is slow now.** There are four causes, and the report tells them apart:

| Cause | Where it shows |
|---|---|
| A new obstacle: a formula was changed, or a function now does something out of the ordinary | `way`, and the cell in `because` |
| More to work out: more formulas on the path, or ranges that grew | `work`, with the formulas that read the most |
| Slopes became dearer: formulas are stepped, or have no slope | `work.slopes` |
| More trials for the same problem: other starting values, other limits | `trials` |

`work` counts formulas and cells instead of measuring time, except for user functions. So it is the same on every computer and can be compared from one day to the next. A view that keeps its set-up in the workbook, as What-if does and the Solver will, keeps the last report with it and compares: "Slower than on 28 December: F20 now calls GetPrice, which makes itself volatile." Goal Seek keeps no set-up and shows only how things stand now.

**At each interface:**

| Interface | What it gets |
|---|---|
| Rust | `survey`, and a `SearchReport` from each search |
| Views | A new question, `WorkbookQuery::FastCalc { inputs, results }`. Its answer has the code, the cell, the function and the sentence of each obstacle and remark, with `work`, and what makes Goal Seek slower. `TrialAnswer::Withheld` keeps its reason, which names the cell from now on |
| C library | `dna_fast_calc(book, inputs, results, &table)`: one row for each obstacle or remark, with code, address, function and sentence. No row that is an obstacle means yes |
| Macros | Nothing. Excel's object model has no such question |

**What a person sees:**

- **Goal Seek and Solver.** As soon as the cells are chosen, one line stands under them: "Fast calculation" or "Slower: F20 calls GetPrice, which reads B7. B7 isn't one of its arguments". It names the first obstacle. It is a remark and never stops the person from pressing OK.
- **While a search runs and after it.** The number of trials, and the way if it is the slower one.
- **What-if.** A result without a value shows its reason in place of a bare question mark.
- **A formula by itself.** Where a view explains a formula, it can ask the same question without inputs and show the answer.

### 5.5 Exploring, and holding back

A function can be called for four purposes:

| Purpose | When | Where the values come from |
|---|---|---|
| `calculation` | The workbook is calculated, also by sheet-calc in a search | The cells |
| `search` | Goal Seek or the Solver, started by a person or a macro | Trial values |
| `exploring` | What-if, and slopes shown to a person | Trial values that nobody entered |
| `entry` | Function Arguments, or F9 on a part of a formula | The cells and what is being typed |

The last two are **exploratory**: the person is looking and has not asked for a result to keep. In Function Arguments and for F9 the function is simply called, as Excel does. The watch of 5.3 isn't needed there, because the cells hold what they show. Asynchronous functions and `RTD` are left out, and the dialog says so.

**When exploring starts.** Opening a view never calls a user function. In What-if the calls begin when the person does something: presses Explore on the proposed model, chooses inputs or results, or moves a mark in a model that was saved earlier. Beside the first of these stands a note: "What-if calculates in the background while you explore. It calls GetPrice and 2 other functions." Until then the view shows what the cells hold. A model without user functions has no such effects and is calculated at once.

**In the code.** `FastCalc::without_calls` leaves out the calls, and a result that needs one has the obstacle `NotCalled`. The view's question `Trials` calls functions only with `calls`, and so does `EvaluateDraftPart`. A function that promises to use its arguments alone, such as `DNACALC.UNCERTAIN`, is always called.

**Suspending it.** While a person explores, the status bar has one item for it:

| Shows | Meaning | A click |
|---|---|---|
| What-if: ready | It is on, and nothing is being calculated | Suspends |
| What-if: 120 of 300 | It is calculating | Suspends, after the call that is running |
| What-if: suspended | Nothing is called | Goes on |

Function Arguments has a small status bar of its own at the bottom with the same three states: "Values: ready", "Values: calculating GetPrice", "Values: suspended". It is there when the formula calls a macro or an add-in function. While suspended, values that need no such call go on, those that are there stay, and the others say that the function isn't called. OK works all the same. Each switch holds for its activity until the workbook is closed. Suspending never touches the ordinary calculation.

**How a function holds back:**

1. **The way that exists: is the function wizard open?** Add-ins ask Windows. Excel-DNA's `ExcelDnaUtil.IsInFunctionWizard()` looks among the windows of Excel's main thread for one whose class name begins with `bosa_sdm_XL` and whose children are one `ScrollBar` and five `EDTBX`. Microsoft's example for the C API looks for the same class name and an empty title. So on Windows, DNA Calc has a hidden window of that kind while it makes exploratory calls, and at no other time. In a search it has none, because Excel's Goal Seek is no wizard. Where our own runtime carries Excel-DNA, off Windows, it answers directly.
2. **A clear way, new.** Two functions that an add-in calls through `xlUDF` and VBA through `Application.Run`:
   - `DNACALC.PURPOSE()` gives the purpose as one of the four words.
   - `DNACALC.HOLDBACK(reason)` says that this call gives no result. Whatever the function returns is thrown away, and the obstacle carries the function's own reason: "F20: GetPrice asks not to be called while exploring".

   A thread-safe function may call both too. In Excel neither exists. The call fails there, and the function goes on as usual, so one add-in serves both programs. In a macro that no formula calls, both fail in DNA Calc as well.

**When a function held back without saying so.** A function that sees the wizard often returns `#N/A` or a text, and that looks like a result. So the first trial of an exploration is made with the values that the cells hold now. If a formula with a user function then gives something else than its cell shows, the function treats exploring differently, or depends on something hidden. The view says so and offers **Calculate it anyway**, which repeats the calls as in a search: without the hidden window, and with the purpose `search`. It isn't offered after `HOLDBACK`. In the code it is `FastCalc::unlike_the_sheet` with the remark `UnlikeTheSheet`; numbers that agree to nine digits count as the same, because another program may have calculated what the file holds.

**Slow functions.** Nobody should start a thousand calls without knowing it and then find the program hanging.

- **The first trial shows how long one takes.** No time is known before it, because a function can take longer with other arguments, or the first time it is called.
- **Goal Seek in the dialog** goes on in turns of a tenth of a second once the goal follows from user functions (`HostSession::goal_seek_turn`, asked with `WorkbookQuery::GoalSeek`). Each turn makes at least one new trial. It gives back every value so far, and the next turn goes over those again without a call, so the host keeps nothing between turns and the trials are those of a search in one go. Its own window shows the number of trials, the nearest value, the time of a trial, **Pause** and **Stop**. After Stop, OK enters the nearest number and Cancel leaves the first one. If the workbook changes meanwhile, the search ends and says so.
- **What-if** also asks in turns and shows how many values it has. After each turn it works out the time for the rest. If that is more than five seconds, it stops and says "What-if has calculated 8 of 300 values. The rest takes about 6 minutes", with the button **Calculate the rest**. What it has is kept. A newer move makes the older questions void, and Suspend ends them.
- **Between the calls of one trial** nothing stops. Stop works when the running trial ends.
- **A search that needs sheet-calc** runs in one go. The window says so first, and the person decides.
- **One call that doesn't return** can't be stopped from outside, in Excel neither. A function that asks `xlAbort` hears of Esc at once. A thread-safe function runs on another thread, so the window stays alive meanwhile.

The tenth of a second and the five seconds are first values, to be tried with real add-ins.

## 6. Gradients

An optimizer that knows only values must try every input to find a direction. With gradients it doesn't. The engine knows each formula and what it reads, so it can give them for much less.

### 6.1 The tape

After a trial by fast-calc, the engine writes down for each affected formula, in the order in which they finished, how much its value changes for each cell it read. An entry is (formula cell, cell read, local slope). An array has entries for each of its cells. This list is the tape, and both directions are one short loop over it:

- **Forward**: start with a change of 1 in one input, or with any direction, and add up along the tape. This gives the slope of every result.
- **Backward**: start with 1 at one result, or with a weight for each, and add up along the tape in reverse. This gives the slope for every input.

The values always come from the ordinary evaluator. The tape adds only the slopes.

### 6.2 Where a local slope comes from

Three sources, tried in this order:

1. **A rule.** For formulas over single numbers with arithmetic, `IF` and functions whose derivative is known. The first set: the operators, `EXP`, `LN`, `LOG10`, `SQRT`, `SIN`, `COS`, `ABS`, `MIN`, `MAX`, `NORM.S.DIST` and `NORM.S.INV`. The formula is walked once, and the value found on the way must have the bits of the evaluator's. If not, the rule isn't used.
2. **A sum.** `SUM`, `SUMPRODUCT` and `AVERAGE` over ranges, where the slope is 1, the other factor, or one part of the count. The range can be cells of a spill. The sums can stand inside a formula that only adds, subtracts, and multiplies or divides by what doesn't move, as in `=SUM(A1:A2)-C1` and `=SUMPRODUCT(A1:A2,C1:C2)/D1`. An array elsewhere in the calculation doesn't switch off rules or sums.
3. **Small steps in one formula.** For everything else, that one formula is evaluated again by the ordinary evaluator with one number it reads moved a little up and then down. Nothing else is calculated. So every function works, and a rule only makes it faster and more exact.

The steps are 6.055E-6 of the number's size, the cube root of 2⁻⁵². If the slopes to both sides differ by more than a thousandth, steps 100 and 10,000 times as large are tried. A gap that grows with the step only means that the formula is strongly curved, and the slope of the smaller step stands. This matters: near the minimum of a square every step looks uneven, and that is where a search ends. A gap that stays is a kink or a jump. A jump that is as high to both sides leaves no gap, so where both agree on a slope the upper side is asked once more, with a hundredth of the step: a slope leaves a hundredth of the change, a jump all of it. Functions that solve an equation themselves (`IRR`, `RATE`, `XIRR`, `YIELD`) stop when they are near enough, so they begin with the larger step.

### 6.3 What the answer says

Each answer is one of these:

| Answer | When | What a caller can do |
|---|---|---|
| A slope, from rules | All the way through rules and sums | Rely on it to about the last digits |
| A slope, from steps | Somewhere on the way a formula was stepped | Rely on it to about five digits |
| Doubtful, with the cell | On the way is a formula whose two sides disagree: a tie in `MAX`, `ABS` at 0, a row number in `INDEX`, a condition exactly at its border | Settle it with two whole trials, one on each side |
| None, with the reason | The result is an error or not a number, or something in section 5 stands in the way | Search without slopes |

Two things aren't visible at the point itself and come as a warning beside the slope: a rounding (`ROUND`, `INT`, `YEAR`) is flat between its jumps, and a condition, lookup or text can switch to another branch further away.

A doubtful cell doesn't always mean a doubtful result. In four real workbooks a condition compares two sums that move together. Moved alone, either sum makes it jump. In the whole model nothing jumps, and two whole trials give 0.0065841 on both sides. So the engine reports the cell and doesn't guess.

### 6.4 The interface

Values are those of 2.1, given and returned as `CalcValue`. Only slopes are plain numbers. Before a search, `survey` (5.4) says what stands in the way.

```rust
impl FastCalc<'_> {
    /// One trial, with its tape.
    pub fn point(&self, inputs: &[Input], at: &[CalcValue], results: &[CellKey]) -> Point;
}

pub struct Input { pub cell: CellKey, pub may_be: Domain }

pub enum Domain {
    Number,
    Whole { from: f64, to: f64 },   // 0 to 1 for yes or no
    Choice(Vec<CalcValue>),         // any values of 2.1, also of different types
}

impl Point {
    pub fn value(&self, result: usize) -> &Result<CalcValue, Obstacle>;
    /// How each result changes when the inputs move along `direction`.
    pub fn forward(&self, direction: &[f64]) -> Vec<Slope>;
    /// How the results, weighted and added, change with each input.
    pub fn backward(&self, weights: &[f64]) -> Vec<Slope>;
    /// The results for each neighbouring value of an input that is a whole number or a choice (6.5).
    pub fn changes(&self, input: usize) -> Vec<Change>;
    /// Whether this result is a sum of the inputs, each times something that doesn't move, so that its slopes hold
    /// everywhere.
    pub fn is_linear(&self, result: usize) -> bool;
}

pub enum Slope {
    By { slope: f64, from: Source, warning: Option<Warning> },   // Source: Rules or Steps
    Doubtful { at: CellKey, slope: f64 },
    None(Obstacle),
}
```

A caller that wants the whole table of slopes goes forward if there are fewer inputs than results, and backward otherwise. A search that only needs values uses `trial` and pays nothing for the tape.

### 6.5 Whole numbers and choices

A slope describes a tiny move, and a whole number or a category has none. So discrete inputs get an answer of their own beside the gradient, and the gradient keeps one meaning.

- **Changes.** For a whole number, the results one step down and one step up, inside its range. For a choice, the results for each other value in its list. Each change is an ordinary trial, exact in every type of 2.1, and works out only what follows from that one input.
- **Slopes for whole numbers.** A solver that first ignores the whole-number condition needs the slope between whole numbers. The gradient gives it as for any number. A choice has no slope: the answer is "none", with that reason.
- **Whether values in between make sense.** The slopes of a whole number say so. In `=A1*Price` 2.5 works and the slope can be trusted. In `=INDEX(Prices,A1)` or `=IF(A1=1,Rent,Buy)` it doesn't: the formula cuts the number off or takes the other branch, and the slope is 0 or doubtful. The rule is that nothing on the way from the input may carry a warning of a jump. A solver then tries the values themselves.

How near two choices are, and which combinations to try, is the solver's business.

### 6.6 How optimizers use it

| Method | What it takes |
|---|---|
| Solver, GRG | One `backward` for the objective and one for each constraint that is near its limit. To follow Excel's path exactly it uses whole trials with Excel's step instead, and that stays possible |
| Simplex LP | The slopes at one point are the coefficients. `is_linear` says for each result whether they hold everywhere. A condition or lookup that depends on an input gives no, also far from its border, and so does an obstacle; neither changes the answer for another result. The final answer is still checked in the sheet's own values |
| Least squares, calibration | The whole table of slopes, by the shorter way |
| Quasi-Newton and interior point methods, also from other libraries | A function that gives value and gradient, which is one `point` and one `backward` |
| Second derivatives | The difference of two gradients along a direction. No code of its own |
| Whole numbers and yes/no, with branching | The method above for each branch, with `changes` to choose where to branch. Where values in between make no sense, trials of the values themselves |
| Categories, neighbourhood search | `changes` for the neighbours, and the gradient for the numbers while the choices stand still |
| Evolutionary, simulation | Values only |
| What-if: what matters most | One `backward` ranks the numbers for a result, and `changes` shows what each choice does |

**The C library** gets the same calls: open for a list of inputs and results, survey, values for many trials, slopes in a given direction, and changes. C has no borrow that keeps the workbook still. So the open object remembers the workbook's revision, and every call after a change answers "the workbook has changed".

### 6.7 Cost and limits

Measured with a trial implementation; Appendix A has the details.

| Case | One trial | The tape on top | Then all slopes of one result |
|---|---|---|---|
| Real set-ups, median | | 0.9 of a trial | less than the tape |
| Real set-ups, three quarters are below | | 2.2 trials | |
| Largest real set-up, 3,972 formulas | 20 ms | 144 ms | 0.5 ms |
| 1,000 option prices, 3,002 inputs | 4.1 ms | 5.1 ms | 1.0 ms |

Trying the 3,002 inputs one at a time takes at least 3,002 trials, about 12 s. The tape takes about 10 ms with the trial in it.

**Limits:**

- **Precision as displayed.** Every cell is then rounded and every slope is 0 or a jump. The answer is "none", with that reason.
- **Rules for more functions** come when a real workbook spends its time in steps. A formula that is stepped over a range of 10,000 moving cells is evaluated 20,000 times, and that is where a rule pays first. Until there is one, the survey says so.
- **Large array formulas.** One that is stepped is worked out two or three times, as a whole, for each moving cell it reads. If it is most of the model, the tape costs about as much as trying the inputs one at a time. With 200 moving cells it took the time of about 140 to 450 trials. The slopes are right, but nothing is gained. Rules for arithmetic element by element, `MMULT` and the functions that only move values would change that, and come first when a real model needs them.
- **User functions.** One that only uses its arguments is stepped like any other, with two calls for each number it reads. It can't give its own slopes.
- **An array that changes its size exactly at the point**, as `=SEQUENCE(A1)` does where A1 is a whole number. A formula that asks for its size says so. One that only counts its cells, `=COUNT(D1:D3)`, has the slope 0 without a warning.

## 7. Goal Seek

### 7.1 Two callers

- **A macro or program** (`HostSession::goal_seek`) searches in the live workbook, with the events held back until the end.
- **The dialog** (`HostSession::prepare_goal_seek`) searches in a copy and gives back an edit, which is entered later. The copy has no VBA or add-in functions. With fast-calc it searches in the live workbook, where nothing is written, and only sheet-calc needs a copy. A goal that follows from user functions is sought in turns instead (5.5), and the number is entered with the edit `GoalSeek { found }`.

Both use one `search` in `goal_seek.rs`. It gets its values from a closure, so fast-calc and sheet-calc are a closure each.

### 7.2 Fast-calc or sheet-calc

Both callers begin with fast-calc. They use sheet-calc for the whole search if

- the goal follows from a formula that draws random numbers. `TODAY`, `OFFSET` and `INDIRECT` don't count, because the clock stands still; or
- the survey or a trial has an obstacle (5.4). The search then begins again from the start. Nothing had been touched.

It doesn't matter whether anybody listens to events, since Excel raises them only after the search.

**Sheet-calc**, for each trial: write the number, calculate what waits, read the goal.

- **What waits** is what an ordinary calculation works out: all that follows from the written cell, and all that was waiting before. As in Excel, a user function that doesn't read the changing cell isn't called.
- **The number is written even if the cell already holds it**, as at the first trial. Otherwise nothing would wait, and a VBA or add-in function behind the goal would run once less than in Excel.
- **A macro does this in the live workbook, the dialog in its copy.** Where the goal follows from the changing cell through a VBA or add-in function, the copy can't serve. The dialog then searches in the live workbook with the macro's code. After a failure the first value is put back.

### 7.3 The end

| | After fast-calc | After sheet-calc |
|---|---|---|
| Found, macro | Write the last trial's value in the cell, then calculate what waits, in manual mode too | Nothing more is calculated |
| Not found, macro | The same: Excel leaves the last trial's value in the cell | The last trial stays |
| Found, dialog | Gives back the edit, which is entered as any edit is | The same |
| Not found, dialog | Gives back no edit | The same |
| Events, macro | No `Change`. `Calculate` once for each trial made, after the search | The same |
| Undo | One step | One step |

- If this last calculation gives the goal another value than fast-calc did, that is a fault in fast-calc. Debug builds stop on it.
- A trial value that isn't a finite number ends the search with the same error in both.
- A goal that reads another workbook is refused.
- One step of Undo is our choice. What Excel does isn't recorded.
- **One known difference**: a volatile VBA or add-in function elsewhere in the workbook runs once at the end of a fast-calc search, and in Excel once for each trial.

### 7.4 The search

The aim is Excel's own row of trials. Of six different searches that we recorded in Excel, ours makes the same trials in one. The others:

| Search | Excel | Ours | What is known |
|---|---|---|---|
| `=A1*A1`, goal 2, from 1 and from empty | 7 and 9 trials | As many | The last bit of one trial value differs. `let step = offset;` in place of the difference of the two inputs gives every bit of both |
| `=IF(ISBLANK(A1),1,A1)`, goal 1, from empty | 0 first, 23 trials, ends at 0.99943359375 | Success without a trial of 0. With 0 first: 6 trials, ends at 1 | Excel reaches 1 as well, where the goal is met exactly, and goes on. An exact hit at the very start does end a search. The rule isn't known |
| `=IF(A1=0,NA(),A1)`, goal 5, from empty | 83 trials, no success | An error after 1 | Excel's trials after the error are our row of steps with 18 left out. Which ones, and why it ends there, isn't known |
| `=ROUND(A1,0)`, goal 2.5 | 101 trials, no success | As many | The paths part at trial 33. The rule isn't known |

These are rules about numbers, and the repository adds none without fresh Excel answers that didn't help to choose it. So these questions to Excel come before any code:

1. When does an exact hit end a search: with the changing cell empty, 0 or another number, and on the first or a later trial?
2. After an error at the start, or in the middle, which steps are left out? With errors over ranges of different width.
3. On a plateau, what follows the first crossing? With `ROUND`, `INT` and a plain step, from several starts.
4. Does the rule for the last bit hold for other functions and starts?
5. What does a data table show over a cell that a VBA or add-in function reads?

## 8. Building it

### 8.1 What isn't built yet

| Missing | Where it belongs |
|---|---|
| Our runtime for Excel-DNA off Windows asks `DNACALC.PURPOSE` for `IsInFunctionWizard` | 5.5 |
| Stopping between the calls of one trial, and stopping a search that needs sheet-calc | 5.5 |
| What-if beginning with the ends of each curve, and drawing what it has | 5.5 |
| A click on the line in Goal Seek that goes to the cell, and a list if there are more obstacles | 5.4 |
| The last report kept with a set-up, to compare with | 5.4, once the Solver keeps its set-up |
| The search with Excel's own trials in every case | 7.4 |
| The C library's calls | 5.4 and 6.6 |

Data tables share this code, so every change passes the repository's gate for performance and leaves the data tables in the corpus as they are.

### 8.2 Tests

- **Real workbooks.** `trials_in_workbooks_give_the_bits_of_a_calculation` in `calc-host/tests/trials.rs` compares fast-calc with the judge. It reads the Solver's own names from each workbook in a folder and makes seven trials for each set-up: a small move of all inputs, double, the other sign, zero, a half, one more, and one input alone. It counts the values that moved, because a set-up in which nothing moves proves nothing.
- **Every type in 2.1**, as an input and as a result, fast-calc against the judge, with a list of those refused. Through Rust, the C library and the view.
- **Arrays**: every kind in 2.2, fast-calc against the judge in every cell of the spill, with trials that make it grow, shrink, run into a filled cell and come out empty; slopes against whole trials.
- **Every row of the table in section 5**, fast-calc against the judge.
- **The survey and the trials agree.** For every row of section 5, and in all real set-ups: where the survey has no obstacle, every trial answers, and where it has one, a trial that reaches it gives that obstacle, with the same cell and code. Where addresses are worked out, the trial may find more. Cases cover two obstacles at once, one beside the path, one in a branch that isn't taken, and a single formula without inputs.
- **User functions**: each row of 5.3 as a VBA function and as an XLL function, also inside `IFERROR`, `LET`, `MAP` and the criterion of a D function, with the number of calls. A function that behaves for one value and not for the next. A volatile one beside the path.
- **Exploring**: opening each view calls no user function; suspending stops after the running call; the hidden window is found by a copy of the check in Excel-DNA and of the one in Microsoft's example while exploring, and not during a calculation or a search; `HOLDBACK` and its reason arrive; a function that takes a second keeps the window alive between calls.
- **Every function in the catalogue** has an entry in `allows`. Each one that says "steps" is stepped once with ordinary arguments.
- **Gradients**: forward and backward agree; known derivatives come out right; `changes` gives what whole trials give, for numbers, texts and logicals; every slope in the real set-ups agrees with whole trials or is marked doubtful. A small gradient search, in the tests only, solves problems with a known answer.
- **Goal Seek**: both callers, with fast-calc and with sheet-calc, give the recorded rows of trials. Cases cover a goal behind a VBA or add-in function, a user function that must not be called, manual mode, a failure, events and Undo.

These compare the engine with itself, except for Goal Seek's trials. That the engine agrees with Excel is the task of the other tests.

### 8.3 Order of work

| Step | Contents | Done when |
|---|---|---|
| 3a | Exploring (5.5): starting, suspending, the hidden window, calls from Function Arguments and F9, slow functions | An Excel-DNA add-in with `IsInFunctionWizard` holds back in What-if and in Function Arguments on Windows, and calculates in the sheet |
| 4 | The search as Excel does it (7.4) | Excel has answered the questions, and each rule holds for cases that didn't help to find it |
| 5 | The C library's calls (5.4 and 6.6) | A small C program searches with them |

Steps 3a and 5 need no Excel. Step 4 needs a few short runs, and so do `DNACALC.PURPOSE` and `DNACALC.HOLDBACK`, which follow after that.

If a real workbook turns out slow, three improvements are at hand, in this order: the short route for texts, logicals and dates that recalculation already has; a list in place of the map of values; and starting each trial in the order in which the last one finished. They don't change what fast-calc answers.

## 9. Open questions

1. **What should a search do while `RTD` or an asynchronous function is still waiting for its answer?** What Excel does isn't recorded. Our Goal Seek ends with an error.
2. **Which worksheets get `Calculate`** after a search when formulas on several sheets follow from the changing cell? Our Excel runs had one sheet.
3. **What should a search do with a circular reference?** 4 of the 139 set-ups have one. All four are large project models, and sheet-calc takes about 20 ms for each trial.
4. **Can an ordinary function call `xlUDF` with a name that Excel doesn't know, without harm?** `DNACALC.PURPOSE` and `DNACALC.HOLDBACK` rest on it, for functions with and without `#` and `$`, and on the same for `Application.Run` in VBA. A short run in Excel answers it.

## Appendix A. Measurements

On 29 December 2026, on a cloud machine with Intel processors, one thread. The set-ups are the 139 different ones in our real workbooks. Many of the workbooks are versions of one model.

### Fast-calc

The times are over the 95 set-ups, in 49 workbooks, where a result follows from the changing cells.

| Per trial | Median | Nine tenths below | Largest |
|---|---|---|---|
| Fast-calc | 22 µs | about 0.5 ms | 19 ms |
| Sheet-calc | 0.24 ms | 10 ms | 95 ms |

- **Same bits**: in seven trials of all changing cells for each of 141 set-ups, 453,018 values moved. 84 differ, all from `RAND()`: the sheet draws anew, and fast-calc keeps the draw. The four set-ups with a circular reference have no value from fast-calc. All others were answered.
- **Goal Seek**, with fast-calc against writing the cells, for the largest models, with the same answer to the last bit: 3.2 s against 10.4 s, and 46 ms against 976 ms. In a model with a circular reference both take the same way.
- **User functions watched**: 17 VBA functions and 5 written in Rust, in 35 formulas. Those that only use their arguments gave the sheet's value, with one call for each formula. Two VBA functions that go through a range cell by cell or with `Offset` have no value in this small test set-up, in the sheet either, so they show nothing. Those that make themselves volatile, read another cell or ask for the active sheet were stopped with that reason, also inside `IFERROR`. One that counts its calls in a static variable gave another number, as it does after any extra calculation. `RTD`, COM and XLL functions weren't tried.
- **Not covered by these runs**: inputs other than numbers, manual mode.
- **Types**: a number, a very small number, -0, texts (also `5` and the empty text), TRUE, `#N/A` and empty were each put in one cell with seven formulas behind it. Fast-calc and the judge agreed in all.
- **A full calculation** took 1 to 107 ms in 16 of the larger workbooks.
- **Kinds of formulas**: about 60 formulas of the kinds in section 5 were run both ways. `RTD`, `#` functions and web requests with a live source were not. Fast-calc gave the value of the sheet, or refused with the reason in section 5.
- **Where the time goes**: into evaluating formulas. No single part takes more than about 6%.

### Gradients

All changing cells of the 139 set-ups were moved. In 94 of them some slope isn't 0. The programs and numbers are in the project files, `solver-design/gradients/`.

- **Pairs of input and result**: 71,974. In 5,437 the slope isn't 0.
- **Against whole trials**, taking the best of three step sizes: 5,308 of them agree within 1E-5, and 97 more within 1E-4. In one of those looked at, the whole trials come closer to the tape as their step grows, so the difference is their own rounding. In another they settle 4E-5 away from it.
- **The other 32**: in 28 the input is a leftover such as 2.7E-16, and the step of the comparison was too small to see. The slope there is 1, as the tape says. The remaining 4 are marked doubtful, and are the condition described in 6.3.
- **Doubtful cells** were met in 10 set-ups.
- **Forward and backward** agree in every pair.
- **In all test workbooks of the repository** up to 400 kB, about 9,000 pairs: every slope agrees with whole trials or carries its mark, apart from four workbooks about last digits and about the limit on arrays in 6.7.
- **Where the local slopes came from**: of 17,046 formulas, 7,923 by rules, 1,638 by sums, 7,462 by steps, and 23 had no value. 62 of the 94 set-ups needed no steps. No rule gave another value than the evaluator.
- **Time of the tape against one trial**: a quarter of the set-ups below 0.4, half below 0.9, three quarters below 2.2, the worst 18.
- **Chain of 1,000 formulas**: trial 2.6 ms, tape 1.2 ms, backward 0.07 ms.
- **Arrays**: 50 formulas of all the kinds in 2.2, each in three trials. All 4,800 values compared are the same as in the sheet, bit by bit, including spills that change size. All slopes agree with whole trials within 1E-6. Spills that are blocked, too large or empty, ties, and texts, errors and logicals among the numbers also give what the sheet gives.
- **Time of the tape for one large array formula**, in trials, with 50 and 200 moving cells: arithmetic element by element 44 and 163, `SORT` 39 and 137, `MMULT` 61 and 249, `LINEST` 73 and 311, `SCAN` 82 and 448. `SUMPRODUCT`, which has a rule: 5 and 15.
- **Noise of functions**: 22 functions were stepped alone. With the two-sided step of 6.2 most slopes were right to 1E-10, `RATE` and `YIELD` to 1E-9, and `XIRR` only to 6E-5, because its search stops early.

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

**The function wizard**

- Microsoft describes how a C API function finds out that it is called from Function Arguments or Replace, and why: it may take long and slow the dialog down ([Call XLL functions from the Function Wizard](https://learn.microsoft.com/en-us/office/client-developer/excel/how-to-call-xll-functions-from-the-function-wizard-or-replace-dialog-boxes)).
- Excel-DNA's check is in its public source, [Excel.cs](https://github.com/Excel-DNA/ExcelDna/blob/master/Source/ExcelDna.Integration/Excel.cs). A comment there names another one, whether the first button of the Standard toolbar is enabled, and says that it seems not to work right in Excel 2013.
