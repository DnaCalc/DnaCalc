# When adding one more cell makes an edit faster

[Generator](occupancy.ps1) · [Parameters](README.md#occupied-ranges-beside-a-dynamic-array) · [Medians and ranges](occupancy-cb18d9bf8.csv)

With 128 formulas mentioning an unchanged column of **65,536 ones**,
an A1 edit took **225.90 ms** in DNA.
At **65,537** ones it took **1.05 ms**.
The SUM was in an IF branch that never ran. Excel took
2.55 and 1.35 ms respectively.
DNA published **more** results in the faster case. At 65,536, a full
DNA recalculation took 1.00 ms.
The single edit was 225× as expensive.

## Workbook and timings

A1 drives a single `=SEQUENCE(1,1,$A$1)` in D1. It never grows.
The N ordinary formulas in C refer to a rectangle of M slots starting
at E257. Neither the data nor these formulas depend on A1 or D1.
For example, with 65,536 slots the `unused` case has
`=IF(0,SUM($E$257:$E$65792),65536)` in C and
`=ROW()+$D$1+C1-65536` in B1, filled down. The expected result in B
is always the row number plus A1. There are no other arrays in this case.

Tables give medians of three trials in milliseconds. Repeat is the last
edit in 1 → 2 → 1 → 2. Parentheses give requested DNA workers. A dash
means no four-worker replay. Published counts DNA results on each edit.
With one driver, N+1 covers B and D. The extra N at 2N+1 cover C.

## A boundary at 65,536 cells

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `dyn-unused-full` | 128 | 65536 | 129 | 1.00 | 2.24 | 225.90 | 216.94 | 2.55 |
| `dyn-unused-full` | 128 | 65537 | 257 | 1.12 | 1.15 | 1.05 | 1.10 | 1.35 |
| `dyn-size-full` | 128 | 65536 | 129 | 1.12 | 1.18 | 249.43 | – | 1.17 |
| `dyn-size-full` | 128 | 65537 | 257 | 1.09 | 1.07 | 1.09 | – | 1.42 |
| `plain-unused-full` | 128 | 65536 | 129 | 1.35 | 2.04 | 0.94 | – | 1.50 |
| `plain-unused-full` | 128 | 65537 | 129 | 1.14 | 1.59 | 0.74 | – | 2.51 |
| `dyn-sum-full` | 32 | 65535 | 33 | 12.48 | 3.74 | 69.37 | – | 1.04 |
| `dyn-sum-full` | 32 | 65536 | 33 | 12.11 | 3.56 | 66.95 | 63.67 | 1.09 |
| `dyn-sum-full` | 32 | 65537 | 65 | 12.37 | 3.61 | 13.62 | 11.30 | 0.91 |
| `plain-sum-full` | 32 | 65535 | 33 | 12.38 | 3.36 | 0.53 | – | 1.01 |
| `plain-sum-full` | 32 | 65536 | 33 | 11.32 | 3.90 | 0.49 | – | 2.13 |
| `plain-sum-full` | 32 | 65537 | 33 | 12.52 | 3.42 | 0.38 | – | 0.93 |

The three single-worker `dyn-unused-full` repeats were
222.46–228.32 ms at the boundary and
0.99–1.09 ms above it.
The dispatch portions alone had medians of
112.89 and 0.21 ms.
Replacing SEQUENCE with the ordinary formula `=$A$1+0` gave
0.94 and 0.74 ms. The `size` variant asks
only for ROWS times COLUMNS. Even an actual SUM over the entire
column segment with 32 readers got faster as the range grew by one.
Four workers reproduced the step for both formula types.

## Moving the driver while holding the data fixed

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `dyn-sum-full-r0` | 32 | 65537 | 65 | 13.22 | 3.55 | 12.82 | – | 0.88 |
| `dyn-sum-full-r1` | 32 | 65537 | 33 | 13.37 | 3.89 | 64.74 | – | 1.07 |
| `dyn-sum-full-r2` | 32 | 65537 | 33 | 12.18 | 3.36 | 55.07 | – | 1.10 |
| `dyn-split-full` | 32 | 65537 | 33 | 11.73 | 4.03 | 64.38 | – | 1.24 |
| `dyn-once-full` | 32 | 65537 | 65 | 13.83 | 2.05 | 12.42 | – | 1.10 |
| `dyn-sum-gap` | 32 | 65537 | 65 | 11.92 | 3.22 | 13.67 | – | 1.40 |
| `dyn-sum-full-w256` | 32 | 65536 | 33 | 10.87 | 2.54 | 41.97 | – | 1.10 |
| `dyn-sum-full-w256` | 32 | 65792 | 65 | 13.79 | 2.74 | 12.53 | – | 1.07 |
| `dyn-sum-full-w256-r1` | 32 | 65536 | 33 | 12.35 | 2.89 | 51.61 | – | 1.61 |
| `dyn-sum-full-w256-r1` | 32 | 65792 | 33 | 12.79 | 3.14 | 47.74 | – | 1.15 |

At M = 65,537, moving the driver from D257 to D258 takes one row
out of its potential spill area. The entire reference stays the same.
The overlap with the potential spill falls from 65,537 to 65,536.
Splitting the SUM into two adjacent bands also puts both references
below the boundary. With 256 columns, the equivalent move takes a
257 × 256 overlap down to 256 × 256.

## Repeated work despite unchanged publication counts

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `dyn-sum-full` | 8 | 4096 | 9 | 1.00 | 1.14 | 1.15 | – | 1.77 |
| `dyn-sum-full` | 64 | 4096 | 65 | 1.58 | 1.25 | 7.70 | – | 1.88 |
| `dyn-sum-full` | 256 | 4096 | 257 | 3.80 | 1.97 | 32.19 | 32.17 | 1.13 |
| `plain-sum-full` | 8 | 4096 | 9 | 1.01 | 1.32 | 0.11 | – | 1.09 |
| `plain-sum-full` | 64 | 4096 | 65 | 1.51 | 1.72 | 0.42 | – | 1.31 |
| `plain-sum-full` | 256 | 4096 | 257 | 3.51 | 1.77 | 1.66 | 1.93 | 1.44 |
| `dyn-once-full` | 8 | 4096 | 9 | 1.06 | 1.05 | 0.28 | – | 1.20 |
| `dyn-once-full` | 64 | 4096 | 65 | 1.26 | 1.19 | 0.61 | – | 2.39 |
| `dyn-once-full` | 256 | 4096 | 257 | 2.75 | 1.48 | 2.01 | 2.75 | 1.23 |
| `dyn-sum-gap` | 8 | 4096 | 17 | 1.14 | 0.99 | 2.19 | – | 0.93 |
| `dyn-sum-gap` | 64 | 4096 | 129 | 2.04 | 1.34 | 9.81 | – | 1.08 |
| `dyn-sum-gap` | 256 | 4096 | 513 | 5.18 | 1.90 | 32.40 | 37.96 | 1.17 |
| `one-sum-full` | 64 | 4096 | 65 | 2.25 | 1.34 | 7.98 | – | 1.08 |
| `cse-sum-full` | 64 | 4096 | 65 | 2.19 | 1.34 | 0.73 | – | 0.90 |
| `past-sum-full` | 64 | 4096 | 65 | 2.13 | 1.37 | 0.69 | – | 1.09 |
| `dyn-max-full` | 64 | 4096 | 65 | 4.95 | 1.77 | 12.33 | – | 1.11 |
| `dyn-index-full` | 64 | 4096 | 65 | 0.84 | 1.19 | 9.56 | – | 1.53 |
| `dyn-count-full` | 64 | 4096 | 65 | 2.83 | 1.19 | 9.38 | – | 2.12 |
| `dyn-sum-zero` | 64 | 4096 | 65 | 1.66 | 1.84 | 8.24 | – | 1.58 |
| `dyn-sum-first` | 64 | 4096 | 129 | 2.23 | 1.51 | 11.52 | – | 1.25 |
| `dyn-sum-last` | 64 | 4096 | 129 | 2.19 | 2.12 | 9.57 | – | 1.40 |
| `dyn-sum-empty` | 64 | 4096 | 129 | 1.87 | 1.17 | 1.44 | – | 1.35 |

* At 256 readers, increasing the referenced area from 64 to 512 to
  4,096 cells gave 2.44, 5.94, 32.19 ms for the dynamic
  driver and 1.70, 1.56, 1.66 ms for the ordinary
  one. Summing once in C1 and linking C2 onward to C1 gave
  1.87, 2.20, 2.01 ms. Each published 257 results.
* The `one`, `cse` and `plain` drivers all evaluate `=$A$1+0`.
  Only the first carries dynamic-array metadata. Moving SEQUENCE just
  to the right of the data (`past`) removes all overlap.
* One missing cell (`gap`) and a stored zero (`zero`) give the same
  arithmetic result. Removing the cell increases publications.
  Omitting the first or last cell tests whether its position matters.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `dyn-unused-full` | 256 | 16384 | 257 | 2.88 | 2.05 | 124.86 | 117.63 | 2.02 |
| `dyn-size-full` | 256 | 16384 | 257 | 2.61 | 1.12 | 114.66 | 114.85 | 1.42 |
| `dyn-sum-full` | 256 | 16384 | 257 | 5.86 | 4.44 | 121.81 | 115.15 | 1.24 |
| `plain-unused-full` | 256 | 16384 | 257 | 2.26 | 1.14 | 1.41 | 1.45 | 1.37 |
| `dyn-literal-full` | 256 | 16384 | 257 | 2.36 | 1.01 | 1.79 | – | 1.54 |
| `past-unused-full` | 256 | 16384 | 257 | 2.56 | 1.17 | 1.80 | – | 1.33 |

At 256 readers and 16,384 cells the untaken SUM took
124.86 ms. Moving the SEQUENCE
to F1 gave 1.80 ms, with
the same C formulas. Replacing each IF by its constant result gave
1.79 ms with the driver still
in D1. The observations fit a cost proportional to readers times
referenced cells over the measured dense ranges below the boundary.
The calculation inside the IF cannot explain that pattern by itself.

## Where a missing value sits

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `dyn-sum-gap-r2048` | 256 | 4096 | 513 | 5.39 | 3.02 | 32.13 | 29.99 | 2.08 |
| `dyn-sum-gap-r2049` | 256 | 4096 | 257 | 5.90 | 2.89 | 44.30 | 46.23 | 2.23 |
| `dyn-sum-gap-r4095` | 256 | 4096 | 257 | 5.72 | 3.52 | 34.69 | – | 2.45 |
| `dyn-sum-gap-r4096` | 256 | 4096 | 257 | 4.02 | 2.34 | 1.75 | – | 1.88 |
| `dyn-sum-full-r4095` | 256 | 4096 | 257 | 3.52 | 3.13 | 34.09 | 31.19 | 1.74 |
| `dyn-sum-full-r4096` | 256 | 4096 | 257 | 5.38 | 3.46 | 2.30 | 2.04 | 3.36 |
| `dyn-sum-zero-r2048` | 256 | 4096 | 257 | 3.84 | 2.60 | 30.38 | – | 1.84 |
| `dyn-sum-zero-r2049` | 256 | 4096 | 257 | 3.71 | 4.20 | 31.49 | – | 2.93 |

Here the hole is in E2305. The `r2048` driver starts on that row,
`r2049` one row below. The `zero` pair puts a literal zero in E2305.
The last two offsets put the driver beside the very last slot and
then just below the rectangle. **A single overlapping slot was enough**
to raise the full rectangle's repeat from
2.30 to
34.09 ms while publications stayed
at 257. For the middle hole, shifting from its row to the next takes
publications from 513 down to 257.

## Varying the number of drivers

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `dyn-sum-full-r1` | 64 | 4096 | 65 | 1.74 | 1.66 | 8.42 | – | 1.48 |
| `dyn-sum-first-r1` | 64 | 4096 | 65 | 2.07 | 3.01 | 17.58 | – | 1.13 |
| `dyn-sum-first-k8-r1` | 64 | 4096 | 72 | 2.14 | 1.66 | 16.09 | – | 1.17 |
| `dyn-sum-full-k32-r1` | 64 | 4096 | 96 | 1.48 | 2.06 | 7.54 | 8.62 | 2.73 |
| `dyn-sum-first-k32-r1` | 64 | 4096 | 96 | 2.75 | 1.49 | 16.19 | 14.22 | 0.87 |
| `dyn-sum-first-k32-r0` | 64 | 4096 | 160 | 2.52 | 1.26 | 10.23 | 8.92 | 1.12 |
| `plain-sum-first-k32-r1` | 64 | 4096 | 96 | 1.64 | 1.30 | 0.52 | – | 1.19 |
| `dyn-once-first-k32-r1` | 64 | 4096 | 96 | 1.80 | 1.25 | 1.06 | – | 1.36 |

The K drivers are stacked down D. B1 checks all K, while B2 onward
use the first. At K = 32 and offset 1, removing the first literal
**above** every driver costs extra even though the published count
stays at 96. Starting one row higher includes the hole, brings
publications up to 160 and reduces elapsed time. Raising K from 1 to
8 to 32 did not multiply the cost by K. The separate `drivers` batch
also varies N at fixed M = 2,048.

## Source leads

The [dynamic invalidation area](../../crates/calc-engine/src/recalc.rs#L5023)
extends from the anchor to the bottom right of the sheet.
[Grouped reader selection](../../crates/calc-engine/src/recalc.rs#L4829)
caches a whole-reader answer by node. If that check cannot rule out
a blank, [the next check](../../crates/calc-engine/src/recalc.rs#L5067)
considers the intersection of each reference with the possible spill.
[The cutoff](../../crates/calc-engine/src/recalc.rs#L5050) assumes a
possible blank above 65,536 cells. For smaller areas and exactly 65,536
it counts [occupied cells](../../crates/calc-doc-model/src/cells.rs#L700).

That explains why the publication change tracks overlap, and suggests
why many formulas reading one rectangle could repeat the same scan.
A hole outside the overlap can require both checks. The timers do not count calls. The earlier [blank cell
probe](REACH.md) varied the number of static arrays. Here the dense
case has no missing data and only one changing array. The large cost is visible even when the readers in C
publish nothing on the edit.


## Verification and reproduction

The 375 paired trials covered 125 batch settings and
123 distinct shape and size combinations. Four-worker replays added
57 DNA trials. All regenerated fixture hashes matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. Excel checked the cell after the
results was blank. DNA checked the saved values on reopening and after
recalculation. First and full publication counts matched the formula
anchor counts. No navigation was timed.

* Windows checkout `cb18d9bf8` used the optimized native perf build
  from `cb18d9bf8`.
  Engine and harness sources matched.
  SHA-256 `85F2BBA932CB29BA2598202FBAF48C3AB394D4F22567EE0629D13E8D11EF0E5B`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 24.6 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for the paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-OccupancyBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Occupancy -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/occupancy-$Id"
}
Invoke-OccupancyBatch grid '8,64,256' '64,512,4096' 'dyn-sum-full,plain-sum-full,dyn-once-full,dyn-sum-gap' 1
Invoke-OccupancyBatch forms '64' '4096' 'one-sum-full,cse-sum-full,past-sum-full,dyn-split-full,dyn-max-full,dyn-index-full,dyn-size-full,dyn-count-full,dyn-unused-full,dyn-literal-full,dyn-sum-zero,dyn-sum-first,dyn-sum-last,dyn-sum-empty,dyn-sum-full,plain-sum-gap' 1
Invoke-OccupancyBatch edge '32' '65535,65536,65537' 'dyn-sum-full,plain-sum-full' 1
Invoke-OccupancyBatch move '32' '65537' 'dyn-sum-full-r0,dyn-sum-full-r1,dyn-sum-full-r2,dyn-split-full,dyn-once-full,dyn-sum-gap' 1
Invoke-OccupancyBatch rectangle '32' '65536,65792' 'dyn-sum-full-w256,dyn-sum-full-w256-r1' 1
Invoke-OccupancyBatch drivers '8,64' '2048' 'dyn-sum-full-k2,dyn-sum-full-k8,dyn-sum-full-k32,plain-sum-full-k32,dyn-once-full-k32' 1
Invoke-OccupancyBatch hidden '64' '4096' 'dyn-sum-full-r1,dyn-sum-first-r1,dyn-sum-first-r0,dyn-sum-full-k8-r1,dyn-sum-first-k8-r1,dyn-sum-first-k8-r0,dyn-sum-full-k32-r1,dyn-sum-first-k32-r1,dyn-sum-first-k32-r0,plain-sum-first-k32-r1,dyn-once-first-k32-r1' 1
Invoke-OccupancyBatch cheap '256' '256,4096,16384' 'dyn-unused-full,dyn-size-full,dyn-sum-full,plain-unused-full,dyn-literal-full,past-unused-full' 1
Invoke-OccupancyBatch cutoff '128' '65536,65537' 'dyn-unused-full,dyn-size-full,plain-unused-full' 1
Invoke-OccupancyBatch clip '256' '4096' 'dyn-sum-gap-r2048,dyn-sum-gap-r2049,dyn-sum-gap-r4095,dyn-sum-gap-r4096,dyn-sum-full-r2048,dyn-sum-full-r2049,dyn-sum-full-r4095,dyn-sum-full-r4096,dyn-sum-zero-r2048,dyn-sum-zero-r2049,dyn-sum-zero-r4095,dyn-sum-zero-r4096' 1
Invoke-OccupancyBatch grid4 '256' '4096' 'dyn-sum-full,plain-sum-full,dyn-once-full,dyn-sum-gap' 4
Invoke-OccupancyBatch edge4 '32' '65536,65537' 'dyn-sum-full' 4
Invoke-OccupancyBatch hidden4 '64' '4096' 'dyn-sum-first-k32-r1,dyn-sum-full-k32-r1,dyn-sum-first-k32-r0' 4
Invoke-OccupancyBatch cheap4 '256' '16384' 'dyn-unused-full,dyn-size-full,dyn-sum-full,plain-unused-full' 4
Invoke-OccupancyBatch cutoff4 '128' '65536,65537' 'dyn-unused-full' 4
Invoke-OccupancyBatch clip4 '256' '4096' 'dyn-sum-gap-r2048,dyn-sum-gap-r2049,dyn-sum-full-r4095,dyn-sum-full-r4096' 4
```
