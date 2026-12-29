# Speed against Excel: the plan

The question: on the same PC, with the same workbook, where is DNA Calc slower than Excel by enough for a person to notice? And where does its time grow faster than Excel's as the workbook grows?

The goal: nothing that takes Excel or DNA Calc more than 0.2 seconds is slower in DNA Calc. Below that nobody can tell.

## What exists

- `cargo xtask bench` times opening, a full rebuild, a full recalculation, a one-cell edit and memory, in both programs. It was last used in November, on two large models (dc-10d9, dc-dxm).
- On one of them a one-cell edit took 0.90 s in DNA Calc and 0.22 s in Excel, with 424 MB against 332 MB. Excel's full recalculation came out faster than its own one-cell edit, so that clock is not trusted yet.
- `docs/plan/VBA_PERFORMANCE.md` has 19 macro programs, timed as plain code and not yet working on a sheet (dc-tey4.7).
- 1,773 of 1,799 macro workbooks open in DNA Calc on Linux: half within 0.2 s of processor time, 1% over 3 s, and five hit the two-minute limit (dc-n1myy). Excel has not been timed on them.
- `cargo xtask bench --models` writes 23 kinds of workbooks in up to three sizes, and `tools/model-drive` drives them through the C library, the object model, COM or Excel, many repetitions each, and compares the values bit by bit (`tools/model-drive/README.md`).
- 47 of those workbooks, of the first 19 kinds and of 200 to 750,000 formulas, macro functions and event handlers among them, were calculated by Excel 16.0.20729 on 27 December 2026: 13.7 million answers. DNA Calc gives the same bits in every one, with one calculation thread or several (dc-f4ueu).
- Excel's times of that day were taken on a busy PC and DNA Calc's in the cloud on one thread, so they only say where to look. By the evening of 28 December calculating everything took DNA Calc 1 to 5 times as long in the large workbooks, 3 to 20 times the morning before, the most where formulas are short and many. Formulas that calculate with single cells holding plain values, numbers since the 28th in the morning and texts, dates and logicals since the afternoon, no longer go through the general evaluator (`calc-fml/src/eval/numbers.rs` and `plain.rs`). The small workbooks, an edit in a large one, and opening a large workbook take it less time than Excel. A fair comparison on one quiet PC is still to come.
- `cargo xtask package onecalc --tuned`, and `DNACALC_TUNED=1` for the Linux package, let the compiler use a recording of these workbooks at work (`tools/xtask-harness/src/tuned.rs`). Measured on Linux on 28 December: 10 to 20% less time for recalculation and 15 to 20% for opening, with the same bits in all 47, from a build that takes twice as long. `--recording <file>` takes a recording made elsewhere, from the same commit and packages; a Windows package built that way on Linux took 20 minutes. Optimisation across our libraries (LTO) gave up to 10% and took three times as long, so it is not used there.
- The four newest kinds use tables with structured references, what-if tables, the functions of an XLL, and a class that watches the application's events as an add-in does. Excel's answers of 28 December are the same bits but for two events more in the last (dc-f4ueu.11), and for XLL functions registered with `#`, which with one thread read a cell before it is calculated (dc-f4ueu.13).
- Nothing yet times saving, single functions, or the screen.

## What to time

| Group | Cases | Excel is timed by |
|---|---|---|
| Opening and saving | 300 corpus workbooks, chosen evenly by size with extra large ones; macros off | `Workbooks.Open`, `SaveAs` |
| Calculating | The same workbooks: rebuild, full recalculation, an edit at the cell with the most dependents, and one with few | `CalculateFullRebuild`, `CalculateFull`, assignment |
| Growth | Our own sheets at 1,000, 10,000, 100,000 and 1,000,000 formulas: long chain, wide fan, lookups, SUMIFS, whole-column references, spilled arrays, volatile cells, links between sheets | the same |
| Functions | Each of the 100 most used functions filled down 100,000 rows | `Range.Calculate` |
| Macros | The 19 programs, then reading and writing cells singly and in blocks, and a macro function in 10,000 cells | a timer inside the macro |
| Add-ins | A trivial and a typical .xll function in 100,000 cells, one thread and many | `Range.Calculate` |
| Editing | Paste, sort, filter, insert rows, find and replace at 100,000 rows | the same command through COM |
| Screen | Key press to cell shown, and scrolling, in the installed DNA Calc | not comparable from outside: DNA Calc's own times, judged against 0.1 s |

The growth group matters most. A workbook twice as slow is a nuisance; one whose time grows with the square of its size cannot be used, and only a ladder of sizes shows it.

## How to keep it fair

- **Same PC, real programs:** the owner's Windows PC, the release DNA Calc as installed and Excel as installed, each with its usual threads. A one-thread time beside it says whether the difference is the work or the sharing of it.
- **A quiet PC:** the fuzzer batches and the answer service keep several Excels busy. They pause for a timing window of about an hour a night, between 05:00 and 06:30. The report gives the load before and after.
- **Alternating runs:** Excel, DNA Calc, Excel, DNA Calc, five of each; the middle time and the spread. The first start is a separate number.
- **Only right answers count:** every formula must have been calculated and must match Excel. A wrong or missing answer is a failure, not a time.
- Excel runs on the private desktop with no setting changed. Corpus workbooks open with macros off; the macro programs are our own.

## Milestones

1. **A clock to trust.** Explain Excel's odd full recalculation (dc-dxm) and repeat two models on two nights. Done when every time is within 5% of the other night's.
2. **The first scorecard.** Twenty workbooks, the growth ladders and the 19 macro programs. Done when each line shows Excel, DNA Calc and the ratio.
3. **The full measurement.** All the groups except the screen. Done when everything more than twice as slow and over 0.2 s has a cause and a bead, in order of how many workbooks it affects.
4. **The screen.** Once the new interface is the installed one.
5. **Keeping it.** The scorecard's DNA Calc half runs nightly on Linux, counted in processor cycles, and a change that slows a line by more than 10% becomes a bead. The comparison with Excel is repeated weekly and for each new Excel build. It never holds up a commit.

Fixing starts with milestone 2: the worst line first, without waiting for the rest.
