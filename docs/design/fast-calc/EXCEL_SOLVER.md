# How Excel's Solver behaves

Excel's Solver is an add-in, and its functions for macros are documented. This page says what they did when called, so that ours can return and store the same. What DNA Calc's own Solver does is in [SOLVER.md](SOLVER.md).

The runs were made in Excel 16.0, build 20729, for Windows, in the region English (South Africa), on small workbooks made for the purpose. Each has a file in [`crates/calc-host/tests/captures/solver/`](../../../crates/calc-host/tests/captures/solver/) with the calls, what they returned, and the cells and names before and after. Where a snapshot equals the one before, the file says `same`, and otherwise it lists only what differs. Most runs were repeated and gave the same. They show what Excel did with these models, not a general rule.

## 1. Making a set-up

| Call | Returns | What happens | File |
|---|---|---|---|
| `SolverOk` with everything in order | 0 | Writes `solver_opt`, `solver_adj`, `solver_typ`, `solver_val`, `solver_eng` and `solver_ver` (3) | set-up |
| … without an objective | 0 | There is then no `solver_opt` | set-up |
| … without a method | 0 | `solver_eng` stays as `SolverReset` left it. The name "Simplex LP" wins over a number given with it | set-up |
| … with kind of objective 4; without changing cells; with method 4 | 2; 4; 5 | Nothing changes | set-up |
| `SolverAdd` with relation 1 to 6 | 0 | Right sides of 4, 5 and 6 become `="integer"`, `="binary"` and `="AllDifferent"` | relations |
| … with relation 7 | 2 | Nothing changes | relations |
| … with ranges of the same size | 0 | Compared cell by cell. The right side may be on another sheet | range-constraints |
| … with a range and a number | 0 | Every cell is compared with the number | range-constraints |
| … with the formula `=$D$1+1` | 0 | Stored as `=Capture!$D$1+1`. Whether it is then solved wasn't tried | range-constraints |
| … with ranges of different sizes | 3 | Nothing changes | range-constraints |
| `SolverChange`, `SolverDelete` | 0 | They look for the left side and relation, and `SolverDelete` for the right side too | transitions |
| … for a constraint that isn't there | 4 | Nothing changes | transitions |
| `SolverReset` | 0 | Removes `solver_opt` and `solver_adj`, sets `solver_num` to 0 and `solver_neg` to 1 | transitions |

Deleting a constraint lowers `solver_num` and leaves the names of the last one behind. They don't count any more.

Names that Solver doesn't know stay, and so does a `solver_num` that is a formula. When the sheet of a right side is deleted, `=#REF!$A$1` is left, which becomes `=#REF!#REF!` once the workbook is saved and opened (invalid).

**Options.** `SolverOptions` returned 0 for everything tried (options). The limits on time and iterations go to `solver_tim` and `solver_itr`, and 0 becomes 2147483647, which is no limit. `solver_neg` and `solver_sho` are 1 for yes and 2 for no.

**In cells.** `SolverSave` writes the model down a column: `=MAX($B$1)` for the objective, `=COUNT($A$1)` for the changing cells, `=$A$1<=5` for a constraint, and last an array of options, `={32767,32767,0.000001,0.01,TRUE,FALSE,FALSE,1,2,1,0.0001,TRUE}`. Into a range that is too small it writes nothing and returns 2. `SolverLoad` replaces the set-up or adds to it. From empty cells, or cells that hold something else, it returns 0 and leaves a set-up without constraints (save-and-load).

## 2. Solving

| Model | `SolverSolve` returns | Cells | File |
|---|---|---|---|
| Linear, with an optimum | 0 | The optimum | solve |
| Constraints that contradict each other | 20 | A1 at 0, which meets neither rule in full | solve |
| Nothing holds the objective back | 4 | A1 at 0 | solve |
| An error in the objective or a constraint | 9 | As before | validation |
| Stopped by the macro that it calls | 6 | Where it stopped | cancel |
| Smooth, `(A1-2)^2+1`, with GRG | 1 | 1.99999999 | smooth-and-evolutionary |
| `ABS(A1-3)` in whole numbers, Evolutionary | 6, as its macro stopped it | 3, the optimum | smooth-and-evolutionary |
| On a protected sheet | The error `#VALUE!`, -2146826273 | As before, also when A1 isn't locked | validation |

Microsoft documents 5, not 20, as "no feasible solution". On a sheet protected before the set-up, `SolverAdd` already gives the error.

**Not below zero.** When `solver_neg` is 1, a changing cell without a lower limit has the limit 0. A constraint on the cell itself counts as its limit: with A1 ≥ -5 the smallest A1 is -5. A constraint on a formula doesn't: with C1 holding `=A1` and C1 ≥ -5 it is 0, and -5 when `solver_neg` is 2 (nonnegative, nonnegative-by-formula). Without a call of `SolverOptions`, a new set-up has 1 (nonnegative-default).

**Whole numbers.** Integer, binary and all different each ended at the true optimum. On the way the cells hold values that aren't whole, and the macro that watches sees them (discrete).

**Bad scaling.** With `C1 = 0.000001*A1`, `C2 = 1000000*A2`, both at most 1, and B1 their sum, the largest B1 is 2. Excel stops at 1 and returns 0, in three runs out of three (models, badly-scaled). Ours gives 2.

**Time limits.** The Evolutionary method, minimizing `ABS(A1-3)` with a limit of 3 seconds, hadn't returned after 30 seconds in two runs, without a macro to stop it (models). Any test that drives it needs its own limit.

## 3. What a macro can see

Solver writes each trial in the cells, with a `Change` and a `Calculate`. One linear model with one changing cell took 9 of each, and the same ten with one call of the macro when it stops at each step. Calculation is manual while it runs, in a workbook set to automatic too, and afterwards it is as it was. Automatic and manual workbooks give the same events (events, events-step-off).

For the linear method the trials begin with A1 at 0, 8, 4 and 1, which looks like its check that the model is linear.

`SolverFinish` with 1 keeps the answer and with 2 puts the old values back. Both return 0, and 2 raises `Calculate` and `Change`. With 0 it returned 1 and kept the answer. `Undo` afterwards fails with error 1004, so Excel's Solver can't be undone (finish, cancel).

The Answer and Sensitivity reports are new worksheets in front of the sheet with the model. The layouts for one small model are in the file (reports).

## 4. Where the documents disagree

- [SolverOkDialog](https://learn.microsoft.com/en-us/office/vba/excel/concepts/functions/solverokdialog-function) swaps the numbers of GRG and Simplex. In [SolverOk](https://learn.microsoft.com/en-us/office/vba/excel/concepts/functions/solverok-function) 1 is GRG and 2 Simplex, and Excel's names agree with it.
- [SolverGet](https://learn.microsoft.com/en-us/office/vba/excel/concepts/functions/solverget-function) leaves out relation 6, all different.
- [SolverOptions](https://learn.microsoft.com/en-us/office/vba/excel/concepts/functions/solveroptions-function) explains `PopulationSize` with the text of `AssumeNonNeg`.
- [SolverSolve](https://learn.microsoft.com/en-us/office/vba/excel/concepts/functions/solversolve-function) lists the codes 0 to 20 without 12.

The arguments of `SolverOptions`, in order: MaxTime, Iterations, Precision, AssumeLinear, StepThru, Estimates, Derivatives, SearchOption, IntTolerance, Scaling, Convergence, AssumeNonNeg, PopulationSize, RandomSeed, MultiStart, RequireBounds, MutationRate, MaxSubproblems, MaxIntegerSols, SolveWithout, MaxTimeNoImp.

## 5. Running it from a script

1. Start an Excel of its own, and note its process, so that only this one is ever closed.
2. Open `SOLVER.XLAM` from Excel's library folder in it. The add-in needn't be switched on.
3. Put a module in a second, temporary workbook that calls `Application.Run "'SOLVER.XLAM'!SolverOk", …` and so on, with the workbook to solve active. That needs the setting that lets programs reach the VBA project.
4. Call `SolverSolve` with `UserFinish` True, or it waits at a window that nobody sees, then `SolverFinish`.
5. Give the whole run a time limit, and afterwards close the noted process if it is still there.

## Not tried

Limits and Population reports, `SolverGet`, the option windows, several starting points, GRG with constraints on formulas, all different over more than two cells, and any other version of Excel.
