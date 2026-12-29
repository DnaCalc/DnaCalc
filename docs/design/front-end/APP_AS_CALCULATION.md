# The App as a calculation

Design note, 22 December 2026. Step 1 is built (dc-vaqcu); the rest is requirements. No format changes.

How a workbook opens as its App, and how people pass one on: [MINI_APPS.md](MINI_APPS.md).

## The idea

The [engine review](../../architecture/review-2026-12-engine/DNA-Calc-Engine-Review.md) (section 25, bet 4) proposes taking a calculation out of an ordinary workbook: choose the result, name the inputs that may vary, and get a specialised calculation that states what it depends on.

The owner's direction, the same day: this is what the App view is for. Making an app in the App builder already chooses inputs and outputs. So the App defines the calculation, and later the engine compiles it to a bit-exact tool or library.

An app is therefore two things with one definition: a page a person uses, and a function with named inputs and outputs.

## What an app must state

| | Today | Needed |
|---|---|---|
| **Inputs** | Each `input` control is bound to an anchored cell. `InputCandidates` proposes cells from validation lists, unlocked cells and form controls | A stable name for each. Its type and allowed values, taken from the cell's validation. The workbook's value as the default |
| **Outputs** | Each `value` control is bound to a cell | A stable name. The full result: number, text, logical, error or a whole spilled array, not the displayed text |
| **Scope** | Not stated | Worked out by the engine, not written by the author: every cell the outputs depend on, back to the inputs |
| **Other cells read** | Not stated | A list of the cells in the scope that are neither formulas nor inputs, such as a rate table. In the workbook they are live. In a compiled app they are fixed at the values published, and the list says so |
| **What the host must provide** | Not stated | The clock, random numbers, add-in functions, macro functions, links to other workbooks, live data. Named as in [PORTABLE_EXECUTION](../PORTABLE_EXECUTION.md), each with the cell that needs it |
| **Calculation settings** | Held by the workbook | Date system, compatibility version, precision as displayed, iteration, language settings. Copied into the definition, because results depend on them |
| **Link to the workbook** | Bindings hold an anchor and an address | The workbook's identity and revision, and for every input, output and calculated step the cell it came from |

Names for inputs and outputs can start as the control's label or the cell's defined name. They must survive a moved cell and a changed label, because code will call them.

## Rules

- **The workbook stays the authority.** The app's answer is the workbook's answer for the same inputs, to the last bit. A compiled app that differs is wrong.
- **Nothing hidden.** If an output reaches a cell, an add-in or a file that the definition does not list, that is an error in the definition, reported with the cell. It is never filled in silently.
- **Refuse with a reason.** A circular reference, a reference that cannot be known in advance (INDIRECT on an input) or a function that acts on the workbook may prevent an app from standing alone. It still runs as a page.
- **Lazy stays lazy.** A branch the workbook would not calculate is not calculated, so an add-in is not called when Excel would not call it.
- **A scenario is a set of input values.** The scenarios the App view already saves are the first test cases of the compiled form.

## Steps

1. **Show what an app depends on** (dc-vaqcu). The App builder gets a panel: inputs, outputs, fixed cells, what the host must provide, and what prevents the app standing alone. It uses the dependencies the engine already has, and it is useful with no compiler: it tells an author that a forgotten cell feeds the result. Built: `WorkbookQuery::CalculationScope` (contract 1.13, `crates/calc-skin-host/src/calculation.rs`) and the panel "What this app depends on" (`apps/dna-view-app/src/depends.rs`). It stops at an input, follows every branch of a formula, and reads the bound graph without calculating. Not listed yet: the calculation settings, and a PivotTable's source behind its cells.
2. **Call an app without the interface** (dc-i6074). Inputs in, outputs back, from the command line and the library, with the ordinary engine on a copy of the published workbook. It is slow and right, and it is the reference for step 3.
3. **Compile it** (dc-4qod7). Future engine work, built on what the [engine campaign](../../architecture/review-2026-12-engine/README.md) adds: shared sums, prepared formulas and prepared what-if calculations. The interface is step 2's, so callers do not change.

Three workbooks test every step: a loan price with a rate, a term and a curve; one that calls an add-in; one with a circular reference. The first must work. The second must name the add-in. The third must be refused, naming the circle.

## For the App view work

These are requirements on [U4.04](UI_PLAN.md) (dc-54zkh) and the page format, recorded for their owners. This note edits neither `dna.page/1` nor `dna.arrangement/1`.

- Keep the difference between an `input` and a `value` control strict. It is the calculation's signature. A control that both shows and writes is an input.
- Do not let an app depend on what only the page knows. A value worked out in the page, or a filter held in the view, is invisible to the calculation.
- Batched and live input are both only ways to supply inputs. The calculation is the same.
- If the page format gains a field for a control's name, make it stable and separate from the label. Until then the binding's anchor identifies it.
- An arrangement needs nothing: which views a workbook offers does not affect what an app calculates.
