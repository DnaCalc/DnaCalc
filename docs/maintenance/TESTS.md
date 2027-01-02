# The tests in groups

Govert asked on 31 December 2026 for tests in a hierarchy: a few for each part of the system, the detailed ones of one part,
those of a release, and everything with its results recorded; tests that ask Excel apart from tests that run on DNA Calc
alone; speed apart from correctness. No test is moved or marked for this. Its area follows from its package and name.

## The groups

| Group | Command | When |
|---|---|---|
| Quick: a few tests of every area | `cargo xtask tests quick` | After a merge, or on another machine, to see whether anything is broken widely |
| One area in detail | `cargo xtask tests area <area>`; `--fast` leaves out the tests of more than 2 seconds; `--page <bundle>` adds the area's cases in the browser | While you review or repair that area |
| Your change | `cargo xtask check` | Before every push (AGENTS.md) |
| Everything, on every system | the workflow `every-system` ([EVERY_SYSTEM.md](EVERY_SYSTEM.md)) and the nightly build | Each night |
| Long runs | the workflow `long-run` ([tools/long-run](../../tools/long-run/README.md)): 20 kinds of work repeated on Windows, and everything Windows and the page can count between them: memory, handles, drawing objects, threads, left files | Before a release, and after work on windows, closing workbooks, add-ins, live data or the page's drawing |
| A release | Everything on every system, all cases of the page in the browsers (workflow `program`), a long run in which nothing new grows, and `cargo xtask scenario` with no workbook worse than the recorded summary | Before a release |

`tests quick` and `tests area` write `target/tests/<group>/tests.tsv`: package, target, name and state of each test, the
same table as `every-system` writes for all tests. `cargo xtask tests areas --from <tests.tsv>` counts such a table by area.

## Areas

The areas are what a person does, the same as in the [list of findings](../reviews/FINDINGS.md). `tools/xtask/test-areas.tsv`
assigns them: the first line that fits a test's package and name decides. Every package has a last line that takes all that
is left, so a new test always has an area, and a test of xtask fails when a new package has no such line. Is a test in the
wrong area, add a pattern above that line. The browser's cases are the package `page`, by the name of their group.

The quick group is `tools/xtask/quick-tests.tsv`. Put a test there when it reaches far for its seconds: a comparison with
recorded answers of Excel rather than one corner. Every area has some, and all together stay below 5 minutes on four cores
once they are built. A test that repeats a finding belongs to its area, not to the quick group. The exception is a
fault of `tools/planted-faults` that no other test of the group sees.

## With Excel and without

No test above starts Excel. Many compare DNA Calc with answers that Excel gave once and that are kept in the repository, so
they run on every system. Asking Excel is separate work on a Windows machine with Excel, and its answers are recorded with
the version that gave them:

| What | Ask Excel | Compare DNA Calc with the answers |
|---|---|---|
| Functions | `cargo xtask capture`, `cargo xtask cells ask` | `cargo xtask corpus`, `cargo xtask differences status` ([RESULTS.md](RESULTS.md)) |
| Whole workbooks with steps | the `scenario.json` of a case, `excel.json` beside it | `cargo xtask scenario` |
| Macros | the questions beside `ordinary_macros` | `cargo xtask tests area macros` |

Where a version of Excel changed an answer both are kept (docs/design/excel-versions.md). For whole workbooks the older one
is `excel-<build>.json`, and `cargo xtask scenario --build <build>` compares with it.

## Speed

A test of correctness may have a time limit only to stop one that hangs, far above what it needs. How time grows with size
is measured apart: `cargo xtask bench --growth --counts` counts the cells visited and the formulas compiled, which don't
vary with the machine, for each shape of workbook at three sizes. The nightly build does this each night and names every
shape that needs a tenth more work than recorded. Compare times only on a quiet machine.

## Long runs

A correct program can still get slower and larger from hour to hour. No single test shows that, so it is a group of its own: `long-run` does the
same work again and again, lets the program rest, and fails when a count grows that `tools/long-run/known.tsv` doesn't accept. A
leak that is found gets a bead, and a repair is proved by the same scenario run again. Growth stays accepted only with its reason.
