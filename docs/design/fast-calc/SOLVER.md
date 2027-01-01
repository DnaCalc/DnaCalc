# The Solver

DNA Calc's Solver is to be at least on par with Excel's. This page says what real workbooks ask of it, how Excel stores and runs a set-up, how ours is built, and which methods fit. Linear models are solved, with whole numbers too (section 5). The other methods, the window and the macro functions aren't built, and the entry in the menu is greyed out.

How the engine gives values and slopes is in [SPEC.md](SPEC.md), and what Excel's own Solver did in recorded runs in [EXCEL_SOLVER.md](EXCEL_SOLVER.md).

## 1. What a solver asks of a workbook

Every solver puts values in the changing cells, looks at the objective and the constraint cells, and decides what to try next. The methods differ in what they ask for between two decisions.

| Method | What it asks | How often |
|---|---|---|
| Goal Seek | One result at one new input | Up to 100 times by Excel's default setting |
| Simplex, for linear models | The slope of every result for every changing cell | Once, then a final check |
| GRG, for smooth models | The same slopes at every new point, and trials along a line between points | Every iteration |
| Evolutionary, for everything else | Results for a whole population of points | Thousands of times |
| Whole numbers, yes or no, all different | The method above again, for each branch | Once per branch |

The Solver is a library of its own. It uses only the engine's public calls. If it needs something they don't offer, the calls are incomplete, and anybody else's solver would miss it too.

Its values are the five types that a cell can hold: number, text, logical, error and empty (SPEC.md, 2.1). The objective and both sides of a constraint must be finite numbers. A trial in which one of them is something else is no candidate, and the search turns away from it. A changing cell can be any of the five, with a list of choices where it isn't a number.

## 2. What real workbooks ask

We looked through the Enron spreadsheets and 8,882 workbooks from the web. 393 files hold some Solver set-up, and 141 worksheets in 80 files hold a complete one, 139 of them different. Many Enron files are versions of each other, so this is a picture and not a statistic.

| In 141 set-ups | Count |
|---|---|
| Reach a given value | 56 |
| Minimize | 70 |
| Maximize | 15 |
| Only one changing cell | 56 |
| No constraints | 48 |
| More than 200 changing cells, Excel's limit | 0 |
| Method stated: GRG, Simplex, Evolutionary | 24, 7, 0 |

Most are small and smooth. They call for a dependable GRG and a sharp search in one cell before they call for scale. In 62 of the 94 set-ups where a result moves, every formula on the way is arithmetic, a sum or another function with a rule for its slope.

## 3. Where a set-up lives

Excel keeps it in the workbook as hidden defined names on the worksheet, one set-up for each sheet. All 141 follow the same scheme, and the codes agree with those that Microsoft documents for [SolverOk](https://learn.microsoft.com/en-us/office/vba/excel/concepts/functions/solverok-function) and its neighbours.

| Name | Holds |
|---|---|
| `solver_adj` | The changing cells |
| `solver_opt`, `solver_typ`, `solver_val` | The objective; 1 maximize, 2 minimize, 3 reach a value; that value |
| `solver_num` | How many constraints there are |
| `solver_lhs1`, `solver_rel1`, `solver_rhs1` and so on | Left side; 1 at most, 2 equal, 3 at least, 4 whole number, 5 yes or no, 6 all different; right side as a number, reference or formula |
| `solver_eng` | 1 GRG, 2 Simplex, 3 Evolutionary |
| `solver_lin` | 1 for "Assume Linear Model", in workbooks from before Excel 2010, which have no `solver_eng` |
| `solver_neg` | 1 if changing cells without a lower limit stay at zero or above, 2 if not |
| `solver_tol`, `solver_cvg`, `solver_drv` and others | The other options |

We read and write exactly these names, so a set-up made in either program opens in the other. A save keeps them all. There are two traps:

- 14 set-ups still carry old constraints numbered above `solver_num`. They must be ignored.
- Many names point to deleted cells. They are shown as such and left as they are, and such a set-up can't be solved until it is repaired.

## 4. How Excel's Solver runs

The recorded trials are in Appendix B of [SPEC.md](SPEC.md) and in [EXCEL_SOLVER.md](EXCEL_SOLVER.md). What matters here:

- **It works in the cells.** Each trial is written, with `Change` and `Calculate`, also in manual mode, so a macro can watch the search. Ours uses sheet-calc when somebody listens. The exact meaning of that is to be settled: the desktop app always has an observer of its own, which mustn't count.
- **Slopes** come from steps of 0.000001 × (1 + the size of the input), backwards at an upper limit, and not always around the current point. These are ordinary trials, so ours can follow the same path where that is wanted.
- **Whole numbers** are found by branching. Solver [first drops the condition, then splits on a cell that isn't whole](https://www.solver.com/excel-solver-integer-programming), with Simplex and GRG alike.

## 5. The parts

**`calc-solver`** holds the methods. It knows nothing of cells, sheets or the engine: variables and results are numbers in a list, and it asks for them through one trait.

| `Model` | Answers |
|---|---|
| `trial` | The results at one point. A result that is an error or a text is no number, and the point is no candidate |
| `linear` | For each result: its coefficients and constant, if it is linear everywhere |
| `goes_on` | Whether to keep searching |

The `Problem` gives each variable its limits and says whether it is whole, and then the objective and the constraints. The `Outcome` says how the search ended, and holds the best point with how far each constraint is missed there. That point is always tried in the model itself before it is called solved, so an answer never rests on the coefficients alone.

GRG adds to the trait the slopes at a point, with how far they can be trusted, and several points at once. Evolutionary adds only the second. A choice from a list is a whole-number variable, its place in the list, so the texts stay with the host.

**`calc-host`** makes a problem from a worksheet and answers the trait.

- `solver_set_up` reads the names of section 3 into cells, and says in a sentence what it can't read.
- `solve` runs a set-up on fast-calc and writes nothing. Putting the answer in the cells is one undo step for the caller, which Excel doesn't offer.
- If the model isn't linear, the answer names the first cell that isn't.
- A right side that is a formula, and cells that must be all different, are refused with a sentence.
- Where fast-calc can't work out a cell (SPEC.md, 5), or a macro listens, each trial will go through the cells by sheet-calc, as Goal Seek does. Such a model has no known coefficients and counts as not linear.

**How it was tried.** 3,000 small random models against trying every corner or whole point, a transport model against HiGHS, and the workbooks of the Enron set that hold a set-up. Of those, 14 set-ups are linear and are solved, each in less than a tenth of a second. In 6 of them the workbook was saved with Excel's answer in the cells, and ours has the same objective to nine digits.

## 6. The methods, in order

1. **One changing cell.** A bracketing search with slopes, for the 40% of set-ups that are really goal seeks. Goal Seek itself keeps imitating Excel's own steps and answer.
2. **Linear models.** The engine says whether the model is linear and gives the coefficients. The simplex method then runs without the workbook, branches on whole numbers, and the engine calculates the final answer. The constraints are checked in the sheet's own values. Built.
3. **GRG for smooth models.** Excel's method is the published GRG2 of Lasdon, Waren, Jain and Ratner. Ours is written from the paper, with slopes from the engine, several starting points and our own scaling.
4. **Whole numbers in smooth models.** Branching over GRG, and trials of the values themselves where values in between make no sense (SPEC.md, 6.5).
5. **Evolutionary, for the rest.** A population of points, calculated side by side. It needs no slopes and takes choices and texts as well as numbers.

The view proposes the method, because the engine knows the formulas, and says why: "C14 rounds, so the smooth method may stop early."

## 7. What "at least on par" means

| | Excel's Solver | Ours |
|---|---|---|
| Changing cells | 200 | No fixed limit |
| Kinds of changing cells | Numbers, whole numbers, yes or no, all different | The same, and a choice from a list of any values |
| Methods | Simplex, GRG, Evolutionary | The same three, proposed from the formulas |
| Reports | Answer, Sensitivity, Limits and others, as new sheets | The same sheets when asked for, and the same numbers live in the What-if view |
| Macros | SolverOk, SolverAdd, SolverSolve and the rest, by reference to the add-in | The same functions and return codes |
| Load and save models | In worksheet ranges | The same |
| Stops and trial steps | Asks the person at limits | The same, and a run can be stopped at any moment with the best point so far |

A choice from a list has no place in Excel's names. Such a set-up can't be opened in Excel, and we say so when it is made.

**The promise.** A numerical search stops when it is close enough, and two good solvers stop at different last digits. So we don't promise Excel's digits. The objective is never worse than Excel's by more than the tolerance in the set-up, and every constraint holds at least as well. The test runs Excel's Solver through its documented VBA functions on the real set-ups and on public problems, and compares.

## 8. Libraries

| Library | Licence | Fit |
|---|---|---|
| [microlp](https://crates.io/crates/microlp) | Apache 2.0 | Pure Rust, runs in the browser, handles whole numbers. Calls itself early-stage |
| [HiGHS](https://crates.io/crates/highs) | MIT | The strongest open solver for this, but C++, and the product is Rust |
| [Clarabel](https://crates.io/crates/clarabel) | Apache 2.0 | Pure Rust, for quadratic models such as portfolios. An interior point method |

Linear models run on microlp, behind the interface of section 5, so that it can be replaced. Its claim that there is no answer is asked again without its simplifications first. HiGHS is used only in tests, as the judge. GRG and Evolutionary are written here. OpenSolver is under the GPL, so no code comes from it.

## 9. Open questions

1. How does our GRG compare with Excel's on badly scaled models? Only the test against Excel will tell. For linear ones, Excel stops early in a case where ours doesn't.
2. How long does Excel's own Solver take for each trial? To be measured with its VBA functions.
3. In the browser the search holds the worker until it ends. It looks often whether it should go on, but how does the page's stop reach a worker that is busy? Goal Seek has the same question with slow functions, and there should be one answer for both.

## Sources

- Microsoft, [SolverOk function](https://learn.microsoft.com/en-us/office/vba/excel/concepts/functions/solverok-function) and its neighbours
- Frontline Systems, [Excel Solver: integer programming](https://www.solver.com/excel-solver-integer-programming)
- Nenov and Fylstra, [Interval Methods for Accelerated Global Search in the Microsoft Excel Solver](https://reliable-computing.org/interval.02/neno.pdf), 2002: slopes and kinds of formulas in an interpreter of Excel formulas
- Moré and Wild, [Estimating Derivatives of Noisy Simulations](https://optimization-online.org/wp-content/uploads/2010/11/2787.pdf), 2010
- Audet and others, [CatMADS](https://arxiv.org/pdf/2506.06937), 2025: search among categories by neighbourhoods. Known from its summary
- Lasdon, Waren, Jain and Ratner, GRG2, ACM Transactions on Mathematical Software 4(1), 1978, [doi 10.1145/355769.355773](https://doi.org/10.1145/355769.355773). To be read before method 3
