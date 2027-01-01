# Unrelated whole-row or whole-column reports can dominate an edit

With 2,048 active formulas and 2,048 independent whole-column sums,
editing A1 in DNA took **274 ms** if the summed columns were to the
left of the active formulas and **14 ms** if they were to the right.
Spelling the earlier columns as full-height rectangles also took **13 ms**.
Only 4,096 results were published on each write in all three cases.

Ordinary repeat edits became cheap. Add **one INDIRECT** that changes
its target between A1 and A2 and the third write took **1,091 ms versus
17 ms**. Even the fastest earlier-band trial (815 ms) exceeded the
slowest later-band trial (21 ms) by over 38 times. The corresponding
Excel medians were 4.99 and 4.69 ms. The row version showed the same pattern.
DNA peak private memory for the column pair was similar at 30.76 and
30.58 MiB, measured through the saved-file checks.

## Largest cases

Medians of three trials in milliseconds for N = P = 2048. First is DNA's
initial calculation. Full is a subsequent full calculation. Edit, restore
and repeat are the three A1 writes. Dispatch is included in the first write.
`-after` moves the referenced band past the active formulas. `offset` adds
one fixed OFFSET and `single` adds one changing INDIRECT.

| Shape | DNA first | Full | Edit | Dispatch | Restore | Repeat | Excel edit | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| row-sum | 457.88 | 38.92 | 311.87 | 297.38 | 13.16 | 11.48 | 6.26 | 3.67 |
| row-sum-after | 115.39 | 40.11 | 15.94 | 2.05 | 15.69 | 17.38 | 4.50 | 4.94 |
| row-rect | 54.05 | 32.23 | 14.86 | 2.14 | 11.90 | 12.96 | 7.48 | 3.83 |
| row-rect-after | 97.74 | 49.77 | 20.51 | 2.83 | 18.45 | 14.87 | 29.32 | 3.33 |
| row-offset | 376.01 | 32.51 | 680.85 | 323.29 | 330.48 | 320.51 | 5.38 | 3.52 |
| row-offset-after | 88.37 | 28.51 | 15.68 | 2.18 | 14.13 | 15.08 | 5.99 | 3.75 |
| row-single | 459.78 | 37.38 | 623.14 | 315.47 | 951.29 | 869.16 | 8.27 | 5.18 |
| row-single-after | 89.38 | 32.41 | 15.25 | 2.07 | 15.58 | 16.43 | 7.34 | 3.61 |
| col-sum | 380.28 | 30.84 | 273.93 | 260.02 | 11.66 | 11.23 | 9.07 | 7.01 |
| col-sum-after | 88.65 | 28.24 | 14.03 | 2.29 | 11.82 | 12.01 | 8.65 | 6.50 |
| col-rect | 92.21 | 31.04 | 13.24 | 2.19 | 11.46 | 12.66 | 8.71 | 5.71 |
| col-rect-after | 88.31 | 29.75 | 14.26 | 2.68 | 13.59 | 14.09 | 9.50 | 6.59 |
| col-offset | 383.43 | 40.74 | 654.87 | 351.95 | 257.13 | 285.34 | 5.98 | 5.02 |
| col-offset-after | 98.96 | 36.53 | 17.74 | 2.34 | 16.28 | 14.38 | 6.82 | 5.28 |
| col-single | 363.73 | 36.71 | 626.14 | 311.83 | 792.24 | 1091.34 | 7.22 | 4.99 |
| col-single-after | 91.62 | 33.35 | 14.97 | 2.09 | 17.35 | 17.07 | 6.24 | 4.69 |

## Separate the number of active formulas from the number of spans

[Fixture generator](span.ps1) and [shape definitions](README.md#whole-row-and-whole-column-dependencies).
A1 changes from 1 to 2, back to 1, then to 2 again. Each of N formulas
adds its index to A1. N outputs in B read those results. P reports in F
each return seven independently of A1 and the active formulas.
The last B also checks all P reports via COUNTIF. Both bands of sevens
are present in every matched pair. Only the F references move.

For rows, the active formulas sit between bands above and below them.
For columns the bands are to their left and right. At N = 2048 and
P = 1024 the first row report is `SUM(2049:2049)`. Its rectangle control
is `SUM(A2049:XFD2049)`. The analogous column pair is `SUM(G:G)` and
`SUM(G1:G1048576)`. The two spellings cover exactly the same cells.

First write dispatch alone, in milliseconds. In each triple, the first
two columns change the placement of the referenced band. The third
keeps the earlier band and changes the spelling.

| N | P | Rows before | After | Rectangle | Columns before | After | Rectangle |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 128 | 64 | 0.62 | 0.39 | 0.47 | 0.79 | 0.58 | 0.58 |
| 128 | 256 | 2.03 | 0.65 | 0.49 | 2.25 | 0.68 | 0.49 |
| 128 | 1024 | 8.52 | 0.55 | 0.61 | 9.99 | 0.50 | 0.46 |
| 512 | 64 | 1.66 | 1.02 | 0.80 | 2.16 | 0.89 | 0.91 |
| 512 | 256 | 6.08 | 1.05 | 0.92 | 7.16 | 1.69 | 0.98 |
| 512 | 1024 | 46.18 | 0.87 | 0.84 | 36.36 | 0.95 | 0.88 |
| 2048 | 64 | 6.56 | 2.14 | 2.59 | 7.62 | 3.13 | 3.08 |
| 2048 | 256 | 26.53 | 2.27 | 2.63 | 37.01 | 3.07 | 2.00 |
| 2048 | 1024 | 142.07 | 1.90 | 2.28 | 128.81 | 3.02 | 4.06 |

At fixed N = 1024 and P = 512, the number of **distinct earlier spans**
predicts the cost. In the variants batch, reducing their number from
512 to 256 to 128 reduced row dispatch from 30.32 to 15.81 to 7.56 ms.
Keeping all 512 references above the active formulas but sharing one
span per four reports gave 7.85 ms. Columns gave 30.07, 14.04, 7.11
and 9.29 ms respectively.

The core batch also rules out summing the values as a necessary trigger.
An untaken IF branch containing the whole-row SUM took 21.72 ms in
dispatch and `7*ROWS(...)` took 23.11 ms. Repeating one span took
1.11 ms. The column equivalents took 24.88, 27.85 and 1.25 ms.

## When the next edit stays slow

At P = 1024, increasing N from 31 to 32 **reduces** repeat dispatch.
The edit reaches exactly 2N formulas. The table shows dispatch for
the third write, in milliseconds.

| N | Reached | Rows before | Rows after | Columns before | Columns after |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 30 | 60 | 1.87 | 0.21 | 2.24 | 0.22 |
| 31 | 62 | 1.98 | 0.17 | 2.12 | 0.17 |
| 32 | 64 | 0.16 | 0.26 | 0.25 | 0.18 |
| 33 | 66 | 0.18 | 0.18 | 0.20 | 0.16 |

At N = 1024 and P = 512, one volatile formula changes the picture.
`offset` reads A1 with zero displacement. `stable` checks A1 through
INDIRECT. `single` checks A1 at 1 and blank A2 at 2, with a direct A1
dependency throughout. The other 1,023 active formulas stay ordinary
arithmetic. In `fixed` and `switch` all N use the corresponding INDIRECT.

Third write in milliseconds. Dispatch is included in DNA's before time.
The after control moves the reports' references to the later band while keeping the
same volatile formulas.

| Shape | DNA before | Dispatch | DNA after | Excel before | Excel after |
| --- | ---: | ---: | ---: | ---: | ---: |
| row-sum | 6.81 | 0.86 | 5.20 | 2.71 | 4.08 |
| row-offset | 34.22 | 0.83 | 8.14 | 2.49 | 2.36 |
| row-stable | 45.35 | 0.91 | 10.17 | 2.06 | 2.49 |
| row-single | 97.06 | 29.43 | 7.55 | 3.05 | 3.46 |
| row-fixed | 81.12 | 0.71 | 24.92 | 6.41 | 5.36 |
| row-switch | 147.98 | 33.18 | 22.21 | 5.83 | 5.85 |
| col-sum | 9.12 | 0.98 | 5.43 | 2.43 | 2.57 |
| col-offset | 29.88 | 0.67 | 6.53 | 3.30 | 2.47 |
| col-stable | 36.89 | 0.66 | 7.92 | 2.56 | 3.82 |
| col-single | 89.13 | 27.92 | 11.78 | 2.84 | 2.99 |
| col-fixed | 77.49 | 0.89 | 19.17 | 5.82 | 4.83 |
| col-switch | 151.70 | 27.58 | 29.60 | 5.85 | 5.18 |

A fixed target allows cheap repeat dispatch, but time after dispatch
is still elevated. With a changing target both parts stay expensive.

With just one switching INDIRECT, the third write also scales with both
N and P. Increasing P eightfold at N = 1024 raised DNA time for earlier
rows from 25.37 to 204.45 ms. Later rows stayed around 9 ms. The Excel
samples show no comparable multiplication.

| N | P | DNA rows before | After | Excel rows before | After | DNA cols before | After | Excel cols before | After |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 256 | 128 | 7.47 | 2.14 | 1.96 | 1.77 | 7.07 | 2.90 | 2.46 | 1.99 |
| 256 | 1024 | 57.07 | 3.42 | 2.10 | 3.61 | 61.46 | 4.12 | 2.38 | 2.41 |
| 1024 | 128 | 25.37 | 9.29 | 3.30 | 3.14 | 24.63 | 8.08 | 3.31 | 3.55 |
| 1024 | 1024 | 204.45 | 8.31 | 2.55 | 3.04 | 242.83 | 9.23 | 5.10 | 3.92 |

## Why placement could matter

[Reference classification](../../crates/calc-engine/src/recalc.rs#L4725)
records literal whole rows and columns as axis dependencies. Explicit
rectangles follow a different path even at full sheet width or height.
[Dependency discovery](../../crates/calc-engine/src/recalc.rs#L5185)
asks for groups containing each reached formula. The
[reverse index](../../crates/calc-engine/src/graph.rs#L876) seeks from the
start of each axis, skipping duplicate spans and stopping when a span
starts past the queried position. Even a span ending before that position
takes a step. N active cells can therefore encounter N × P distinct-span
steps in total without matching any of the P reports. Each step uses a
tree range query. This interpretation comes from the source. We did not count index steps.

Two different shortcuts matter. [Edit dispatch](../../crates/calc-engine/src/recalc.rs#L5274)
can reuse a route. [Retention](../../crates/calc-engine/src/recalc.rs#L5563)
starts at 64 reached formulas in optimized builds. The [cache key](../../crates/calc-engine/src/recalc.rs#L5421)
includes the dependency index epoch. During [calculation](../../crates/calc-engine/src/recalc.rs#L1996),
even one volatile root excludes the route for edits alone. These conditions
fit both the size threshold and the difference between fixed and changing
references. The suite times calls without instrumenting cache hits.

## How to reproduce

In PowerShell 7 at the repository root, use a separate output folder per
invocation (the default). Each line after the options is one CSV batch.

```powershell
cargo build --locked --profile perf -p xtask-harness
$options=@{Span=$true;Runs=3;PrivateMiB=768;Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'row-sum,row-sum-after,row-rect,row-point,row-skip,row-size,row-same,row-plain,col-sum,col-sum-after,col-rect,col-point,col-skip,col-size,col-same,col-plain' -Active 1024 -Passive 512 # core
& ./tools/scale-suite/run.ps1 @options -Shapes 'row-sum,row-sum-after,row-rect,col-sum,col-sum-after,col-rect' -Active '128,512,2048' -Passive '64,256,1024' # surface
& ./tools/scale-suite/run.ps1 @options -Shapes 'row-sum,row-sum-after,row-half,row-quarter,row-group4,row-group16,row-fixed,row-fixed-after,row-switch,row-switch-after,row-single,row-single-after,row-stable,row-stable-after,row-offset,row-offset-after,col-sum,col-sum-after,col-half,col-quarter,col-group4,col-group16,col-fixed,col-fixed-after,col-switch,col-switch-after,col-single,col-single-after,col-stable,col-stable-after,col-offset,col-offset-after' -Active 1024 -Passive 512 # variants
& ./tools/scale-suite/run.ps1 @options -Shapes 'row-sum,row-sum-after,col-sum,col-sum-after' -Active '30,31,32,33' -Passive 1024 # boundary
& ./tools/scale-suite/run.ps1 @options -Shapes 'row-single,row-single-after,col-single,col-single-after' -Active '256,1024' -Passive '128,1024' # moving
& ./tools/scale-suite/run.ps1 @options -Shapes 'row-sum,row-sum-after,row-rect,row-rect-after,row-single,row-single-after,row-offset,row-offset-after,col-sum,col-sum-after,col-rect,col-rect-after,col-single,col-single-after,col-offset,col-offset-after' -Active 2048 -Passive 2048 # large
```

Measured on Windows x64 at checkout `417026f7a1dc5c65433f29cf47468b06594ea24d`.
Reused the native perf build from `a9c41e37cfdf41ab8c6c2525c00275a31d656a78`
with the edit cycle from `bcb661bf9`. Verified the measured graph and
calculation paths against the checkout. These synchronous worksheets
use no superseding calculation or waiting add-in calls.
Harness SHA-256 `E9CB981537550E335AD8AE2E4A4FF136C822D1C1F8F16A6BBD1D9531CF6FD9CB`.
One requested DNA worker. Private Excel 16.0 build 20729 reported 16
calculation threads. The PC was shared during capture. Compare broad
differences across matched workbooks. Small timing differences are noisy.

Both engines opened identical hash-checked workbooks. The
[CSV](span-417026f7a.csv) gives medians in microseconds and bytes, with
minima and maxima for key timings. Each DNA sample used a fresh process.
Open, initial calculation, full calculation, writes and save are separate.
Dispatch is part of the write. Excel includes COM time for CalculateFull
after warm-up and for each automatic write. Generation and external checks
are outside the timers. Workbook formulas used for checks are included.
No navigation or Excel memory measurements in this family.

All 450 paired samples across 146 distinct configurations passed.
Four configurations were repeated between the core and variants batches.
All B values, the report count, DNA publication counts, saved caches
and reopened calculations matched expectations. The generated XML,
file hashes, private desktop guards and reported medians were checked
against the raw captures. The largest DNA process peak was 33.07 MiB
private. An exploratory TODAY control returned MissingInput in the
standalone harness and was excluded.
