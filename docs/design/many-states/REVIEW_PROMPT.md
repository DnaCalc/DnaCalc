# Review prompt: many states of one workbook

You are reviewing an implementation specification for DNA Calc, a spreadsheet engine in Rust that reproduces Excel's results to the last bit. Your review decides what is corrected before anyone writes the code. Its readers are the project's owner, an expert in Excel's calculation and in numerical programming, and the engineers who will build it. They want to know what is wrong, what is missing and what would be better.

## What you have

- The specification: `docs/design/many-states/SPEC.md` in this checkout.
- The code it builds on, pinned at `a89afdb12`. If this checkout differs from that commit in a file you cite, say so.
- The rules of the repository: `AGENTS.md` and `crates/*/CONTRACT.md`. For the wider engine: `docs/architecture/RECALC_CONTRACT.md`, `docs/architecture/VOLATILITY.md` and `docs/architecture/review-2026-12-engine/README.md`.

Start in `crates/calc-engine/src/data_table.rs`. It has the present way to work out many states, and it is the specification's reference for correctness. Then read `recalc.rs` for `schedule`, `ReadersCache`, `evaluate_with`, `unchanged` and `over_single_cells`; `crates/calc-fml/src/eval/` for the plans and the two short routes; and `crates/calc-value/src/value.rs` for the value type.

## What the work is for

A solver, a data table, Goal Seek and a sensitivity view all ask the same question thousands of times: what would these results be if these inputs held these values? An ordinary recalculation answers it correctly and slowly. The specification proposes a prepared model that answers it fast, with the same bits, for every kind of cell value.

Correctness comes before speed. A design that is 50 times faster and wrong in one workbook in ten thousand is rejected. A design that refuses that workbook with a reason is accepted.

## What to do

**1. Think before you read the solution.** Read sections 1 to 3 of the specification and the code named above. Then write down, in at most one page, how you would solve these three problems yourself: a computed reference (`INDIRECT`, `OFFSET`) that moves between states; an array whose size changes between states; and the conditions under which a part of the calculation may be answered from memory. Put that page in your report unchanged, even if you later prefer the specification's answer.

**2. Check the facts.** For each statement about present code in sections 3 to 6 and 9, check it against the source. List the wrong or misleading ones, with file and symbol. Say how many you checked.

**3. Try to break the design.** Look for a workbook, a series of states and an order of calls for which the prepared model, as written, gives another value, type or error than entering the values and recalculating. Work through at least these areas, and any others that you think are weaker:

- the claim in 5.4 that the affected set is complete, and that running a step early changes nothing
- arrays that grow, shrink or become blocked, including readers of blank cells they might fill, and single cells as well as ranges
- `change` in 5.7: due marks, the stop at an identical value, steps outside the needed set, skipped steps after a remembered group, and a workspace left halfway
- formulas that read different cells in different branches, and withheld values in the branch not taken
- every type: a slot whose kind changes between states, blanks against empty texts and 0, -0, subnormal and overflow numbers, texts that look like numbers, errors passing through functions that catch them, values with metadata
- the key and the grouping in section 6: anything a formula can depend on that isn't in its key, in the model's stamp or fixed
- state that one formula leaves for another, such as the week start, floating-point status and random draws
- precision as displayed, and formulas that read formats, hidden rows or a formula's text
- the base comparison in 5.2: models it would wrongly refuse, and faults it can't see

**4. Judge the slopes in section 7.** Check the rules for how kinds combine, the exact rules, the backward pass, the choice of steps and what is said about the simplex method. Look for a case where the engine would report `Exact`, `None` or `Linear` and be wrong.

**5. Judge the design as a whole.** Is there a simpler structure that keeps the rules of section 2? Which parts don't earn their complexity? What will hurt when the engine changes later? Do the calls in section 8 suit a solver writer, a C program and a view, and what would you need that they lack? Are the numbers in section 11 good tests of success? Say which stage you would cut, move or split.

**6. Answer the seven questions in section 12.** Give one answer each, with the reason that decided it.

## How to work

- You may build and run code in this checkout. A small test that shows how the present engine behaves is worth more than a paragraph about it. `crates/calc-host/tests/trials.rs` is a good place to copy from. Build only the crates you need, with `CARGO_INCREMENTAL=0`. Don't run the whole test suite.
- The prepared model isn't built, so you can't run it. For its behaviour, walk through the listings of the specification step by step with a concrete workbook, and show the walk.
- Everything known about Excel here comes from its documentation and from watching it from outside. Don't rely on what you may recall of Excel's internals. If a finding depends on what Excel does and you have no source, say what should be tried in Excel.
- Leave the specification and the source as they are. Put test code and notes in `review-work/`. Don't commit, push or contact anyone.
- Nobody is there to answer questions. If something is unclear, choose the most sensible reading, say which one, and go on. If one part is blocked, finish the others and say what wasn't done.
- The specification's authors have a view, and you don't owe it agreement. If a part is sound, say so in a line and spend your effort where it isn't. Don't fill the report with small points of style.
- Before you report a fault, try to disprove it: look for the check elsewhere in the code or the specification that already prevents it. Keep only what survives.

## The report

Write it to `review-work/REPORT.md`, in plain English with full sentences.

1. **Verdict**, at most 150 words: can stage 1 be built from this specification? If not, what must change first?
2. **Findings**, the most serious first, numbered F1, F2 and so on. For each:
   - severity: *wrong result*, *gap* (an engineer would have to guess), *cost* (slower or more complex than needed) or *wording*
   - where: section of the specification, and file and symbol in the code
   - the smallest example: cells and formulas, the states in order, what the design gives and what a recalculation gives
   - how you know: *ran it*, *read in the code*, *walked through the listing* or *reasoned*
   - the change you propose, as text that could replace the present text
3. **Your own page** from task 1, and where it differs from the specification.
4. **Facts checked**, with the wrong ones.
5. **Slopes**, **the whole design** and **the seven answers**.
6. **Tests to add**: concrete workbooks and states, at least one for each *wrong result* finding.
7. **What you didn't check.**

You are done when each area of task 3 has either a finding or a line that says what you tried and why it holds.
