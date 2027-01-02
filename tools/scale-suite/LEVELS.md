# The cost of empty dependency levels between array formulas

[Generator](levels.ps1) · [Parameters](README.md#dependency-levels-around-array-formulas) · [All timings and ranges](levels-a9b172f49.csv)

Changing **one formula** in a 24,576-formula workbook reduced DNA's
four-worker full calculation from 237.34 to 59.31 ms. The repeated edit
fell from 266.19 to 64.97 ms. All 24,576 formulas still changed, and all
results were identical. On the same two files Excel took 7.29 and 5.99
ms for full calculation and 16.75 and 11.70 ms for the repeated edit.
The Excel ranges overlapped on both measurements. On DNA the slowest
four-worker full calculation of the cut case (59.86 ms) was still
well below the fastest original (233.61 ms).

## Reproducing the difference

Start with a chain of M formulas in B. Each of the following N rows has
a C formula that reads the last link, a D formula and a one-cell dynamic
array E that read A1 directly, and a B formula checking that all three
agree. This places very different dependency depths next to each other
between consecutive arrays. Nothing needs to spill into another cell.

* `mix-array-cut1` replaces `=B16383+1` with `=ROW()+$A$1` in B16384.
  All earlier links remain in the workbook and depend on A1 as before.
* `deep-array` keeps the long chain connected and makes D and E read
  its last link too. `flat-array` makes all three read A1 directly.
* `mix-plain` leaves every formula expression unchanged and writes E
  as ordinary cells.

Tables show medians of three runs in milliseconds. N counts rows of
readers, M counts initial links. Full is a full recalculation. Repeat is
the last change of A1 in 1 → 2 → 1 → 2. Numbers in parentheses are
requested DNA workers. A dash means no matching replay in that batch.

| Case | N | M | DNA full (4) | Excel full | DNA repeat (4) | DNA repeat (1) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `mix-array` | 2048 | 16384 | 237.34 | 7.29 | 266.19 | 94.04 | 16.75 |
| `mix-array-cut1` | 2048 | 16384 | 59.31 | 5.99 | 64.97 | 72.51 | 11.70 |
| `deep-array` | 2048 | 16384 | 58.56 | 6.49 | 79.95 | 66.64 | 11.32 |
| `flat-array` | 2048 | 16384 | 58.13 | 5.71 | 61.67 | 65.88 | 11.00 |
| `mix-plain` | 2048 | 16384 | 40.85 | 6.12 | 43.37 | 57.87 | 11.05 |

For the original and cut workbooks the dispatch part of the repeated
edit took 8.36 and 8.54 ms with four workers. The difference
also appeared with two workers at 276.23 and 73.57 ms for the whole
edit. With one worker the ranges overlapped (66.54–97.49 and
72.42–75.07 ms). The CSV includes first calculation, restore, save and
process memory, plus ranges for the calculation and edit timings.

## Varying the level gap and the number of repetitions

At M = 8,192, raising N from 64 to 256 to 1,024 increased the extra
time over `cut1` from 1.67 to 9.94 to 49.88 ms on repeat. At N = 1,024,
raising M from 256 to 2,048 to 8,192 took the difference from near zero
to 10.97 to 49.88 ms. With one worker at 1,024 × 8,192 the two medians
differed by only 0.08 ms.

| Case | N | M | DNA full (4) | Excel full | DNA repeat (4) | DNA repeat (1) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `mix-array` | 64 | 8192 | 16.68 | 2.34 | 18.48 | 18.64 | 4.81 |
| `mix-array-cut1` | 64 | 8192 | 15.06 | 3.72 | 16.81 | 15.79 | 3.31 |
| `mix-array` | 256 | 8192 | 29.94 | 2.62 | 31.76 | 19.79 | 3.72 |
| `mix-array-cut1` | 256 | 8192 | 17.88 | 2.83 | 21.82 | 21.73 | 4.25 |
| `mix-array` | 1024 | 256 | 17.40 | 2.26 | 19.90 | 19.70 | 4.17 |
| `mix-array-cut1` | 1024 | 256 | 17.73 | 4.29 | 21.02 | 19.56 | 4.78 |
| `mix-array` | 1024 | 2048 | 29.63 | 3.76 | 33.49 | – | 5.10 |
| `mix-array-cut1` | 1024 | 2048 | 18.93 | 3.01 | 22.52 | – | 5.79 |
| `mix-array` | 1024 | 8192 | 81.15 | 3.61 | 83.38 | 32.38 | 7.08 |
| `mix-array-cut1` | 1024 | 8192 | 28.19 | 3.64 | 33.50 | 32.30 | 7.60 |

Keep the number of formulas fixed and move the restart point. The
suffix gives the number of links on the final path to C. Longer paths
were generally more expensive. Adjacent lengths 8,191 and 8,192 do
not establish a sharp boundary. Across this sweep, four-worker DNA
repeat medians spanned 51.73–146.82 ms. Excel stayed between 7.83 and
10.94 ms.

| Case | N | M | DNA full (4) | Excel full | DNA repeat (4) | DNA repeat (1) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `mix-array-cut1` | 1024 | 16384 | 41.10 | 4.84 | 51.73 | 58.03 | 9.14 |
| `mix-array-cut32` | 1024 | 16384 | 46.33 | 5.07 | 56.06 | – | 9.18 |
| `mix-array-cut512` | 1024 | 16384 | 48.87 | 5.81 | 53.02 | – | 9.58 |
| `mix-array-cut2048` | 1024 | 16384 | 62.04 | 7.13 | 58.43 | – | 9.27 |
| `mix-array-cut4096` | 1024 | 16384 | 69.02 | 4.88 | 72.03 | 49.85 | 7.83 |
| `mix-array-cut8191` | 1024 | 16384 | 93.70 | 4.51 | 113.98 | – | 8.62 |
| `mix-array-cut8192` | 1024 | 16384 | 104.41 | 4.88 | 105.65 | 50.61 | 7.89 |
| `mix-array-cut12288` | 1024 | 16384 | 112.22 | 4.95 | 119.39 | 62.55 | 10.94 |
| `mix-array` | 1024 | 16384 | 139.50 | 4.88 | 146.82 | 56.45 | 8.24 |

## Other ways to produce the gap

Swapping C and D preserves the slowdown. A one-cell SEQUENCE shows
it too. A legacy one-cell array without dynamic array metadata was
close to the plain case. A real two-column spill has extra work in
both layouts, including checking the child in F.

| Case | N | M | DNA full (4) | Excel full | DNA repeat (4) | DNA repeat (1) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `mix-array` | 512 | 8192 | 44.95 | 3.51 | 45.73 | 27.96 | 5.24 |
| `mix-one` | 512 | 8192 | 43.45 | 3.81 | 50.16 | 29.50 | 4.65 |
| `mix-cse` | 512 | 8192 | 20.48 | 4.36 | 21.35 | 35.56 | 5.61 |
| `mix-plain` | 512 | 8192 | 17.81 | 3.02 | 18.79 | 33.66 | 4.64 |
| `mix-spill` | 512 | 8192 | 84.12 | 3.52 | 86.75 | 106.05 | 5.93 |
| `swap-array` | 512 | 8192 | 45.07 | 3.37 | 45.08 | 30.55 | 5.12 |
| `deep-array` | 512 | 8192 | 20.73 | 4.61 | 22.78 | 28.46 | 6.74 |
| `deep-one` | 512 | 8192 | 23.42 | 3.90 | 24.16 | 26.44 | 5.21 |
| `deep-spill` | 512 | 8192 | 62.74 | 3.21 | 62.57 | 75.57 | 7.00 |

In `climb` each successive C adds one to the previous C. This makes
the level gap grow within a single list, even with just one seed.
At 4,096 rows the four-worker repeat took 108.77 ms, compared with
68.72 ms keeping C at a fixed depth or 38.40 ms using ordinary cells
for E. Marking every eighth row instead brought it down to 60.81 ms.

| Case | N | M | DNA full (4) | Excel full | DNA repeat (4) | DNA repeat (1) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `climb-array` | 512 | 1 | 7.90 | 3.80 | 8.90 | 7.79 | 5.90 |
| `climb-plain` | 512 | 1 | 5.50 | 5.53 | 5.41 | 8.05 | 4.14 |
| `mix-array` | 512 | 1 | 8.95 | 2.40 | 8.92 | 9.47 | 4.16 |
| `climb-array` | 2048 | 1 | 43.44 | 7.09 | 43.20 | 33.68 | 10.48 |
| `climb-plain` | 2048 | 1 | 18.50 | 6.31 | 18.64 | 26.23 | 8.06 |
| `mix-array` | 2048 | 1 | 29.84 | 4.66 | 32.83 | 36.12 | 9.25 |
| `climb-array` | 4096 | 1 | 99.89 | 12.49 | 108.77 | 66.06 | 17.11 |
| `climb-plain` | 4096 | 1 | 37.85 | 9.63 | 38.40 | 55.58 | 15.57 |
| `mix-array` | 4096 | 1 | 64.82 | 5.20 | 68.72 | 77.65 | 17.65 |

## Spacing can make fewer arrays slower

With only 256 links, the cost changes abruptly near specific spacings.
For `flat` and `deep` all three input columns are at the same depth.
A stretch between two marked E cells K rows apart contains 3K − 1
ordinary input cells at that depth. Going from 21 to 22 therefore crosses
64. In `mix`, D and the ordinary E cells contribute 2K − 1 at one
depth, while C contributes K at another. The corresponding crossings
are 32 → 33 and 63 → 64. DNA [can start parallel evaluation](../../crates/calc-engine/src/recalc.rs#L3514)
at 64 positions. With cheap formulas the extra scheduling can cost more
than the work saved. The one-worker replays were noisy, including a
jump for `flat` too. Use the exact thresholds as leads for profiling.

| Case | N | M | DNA full (4) | Excel full | DNA repeat (4) | DNA repeat (1) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `flat-array-stride21` | 1024 | 256 | 14.03 | 3.42 | 15.77 | 28.12 | 6.19 |
| `flat-array-stride22` | 1024 | 256 | 23.98 | 3.04 | 24.58 | 49.56 | 10.76 |
| `deep-array-stride21` | 1024 | 256 | 17.82 | 3.60 | 18.21 | 34.81 | 5.18 |
| `deep-array-stride22` | 1024 | 256 | 23.06 | 4.98 | 27.38 | 34.98 | 6.48 |
| `mix-array-stride21` | 1024 | 256 | 14.84 | 4.39 | 16.92 | 32.70 | 5.83 |
| `mix-array-stride22` | 1024 | 256 | 16.97 | 3.69 | 16.64 | 31.20 | 6.34 |
| `mix-array-stride31` | 1024 | 256 | 15.84 | 2.83 | 16.52 | 36.55 | 5.77 |
| `mix-array-stride32` | 1024 | 256 | 16.21 | 3.19 | 17.03 | 22.69 | 5.08 |
| `mix-array-stride33` | 1024 | 256 | 20.52 | 3.68 | 21.72 | 29.36 | 8.24 |
| `mix-array-stride63` | 1024 | 256 | 17.00 | 4.30 | 18.57 | 27.88 | 6.00 |
| `mix-array-stride64` | 1024 | 256 | 21.95 | 2.92 | 28.26 | 22.77 | 5.23 |
| `mix-array-stride65` | 1024 | 256 | 22.36 | 2.91 | 23.18 | 27.11 | 7.48 |

A separate [eligibility check](../../crates/calc-engine/src/recalc.rs#L3278)
uses a [default minimum](../../crates/calc-engine/src/state.rs#L611) of
1,024 formulas for the wave. With M = 512, moving from N = 127 to 128
crosses it. For `deep-array-stride24` the repeat moved from 3.26 to
4.47 ms. For `mix-array-cut1` it moved from 3.31 to 3.21 ms. Small
timings vary, so the CSV includes 126 through 130 and nearby spacings.

With heavier C formulas, the direction at 64 reverses. Each C now
sums 128 integers and subtracts the same constant. The largest difference
comes from moving the **same 16** one-cell arrays. Putting them together
at the beginning or end leaves most rows available to evaluate together.

| Case | N | M | DNA full (4) | Excel full | DNA repeat (4) | DNA repeat (1) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `mix-plain-work128` | 1024 | 256 | 19.84 | 4.80 | 18.89 | 62.99 | 5.56 |
| `mix-array-stride32-work128` | 1024 | 256 | 50.89 | 3.39 | 55.37 | 77.54 | 6.70 |
| `mix-array-stride33-work128` | 1024 | 256 | 63.01 | 2.48 | 68.03 | 78.85 | 4.62 |
| `mix-array-stride63-work128` | 1024 | 256 | 61.77 | 2.35 | 58.19 | 66.58 | 4.75 |
| `mix-array-stride64-work128` | 1024 | 256 | 46.30 | 3.19 | 47.86 | 74.47 | 6.73 |
| `mix-array-pack64-work128` | 1024 | 256 | 20.98 | 4.43 | 23.19 | 69.69 | 5.14 |
| `mix-array-front64-work128` | 1024 | 256 | 20.22 | 3.03 | 20.76 | 76.83 | 4.72 |

## Where to look

DNA assigns [dependency levels](../../crates/calc-engine/src/recalc.rs#L3299)
for eligible multi-worker calculations. Without arrays the scheduler
walks the grouped levels once. With arrays it [groups each stretch of
ordinary formulas separately](../../crates/calc-engine/src/recalc.rs#L3436).
For each stretch it allocates and copies offsets, computes cumulative
counts and calls `run_level` across the entire interval from the lowest
to the highest level. Empty levels still have entries. The cost of these
loops scales with the sum of the interval widths. Repeating an M-level
gap N times can therefore cost work proportional to N × M even with
only M + 4N formulas. The controls vary that gap, the number of stretches
and whether DNA takes the multi-worker path. These timings support the
mechanism without directly counting calls or profiling allocations.

## Checks and reproduction

The 603 paired trials covered 201 batch settings with 200
distinct combinations of shape and size. Replays with one or two requested workers added
240 DNA trials. Regenerated files matched the hashes used across engines
and worker counts. Every B result matched its row number plus A1 after
each calculation, edit, restoration and repeat. Excel checked the next
cell was blank. DNA also checked the saved values after reopening and
again after recalculation. DNA published all M + 4N anchors
on the first and full calculations and on all three changes. No navigation
was timed in this round.

* Windows, paired checkout `a9b172f49`. Reused the optimized native
  perf build from `fc47beb6d` with identical engine and harness
  sources. Executable SHA-256
  `BFEDA062E98292D2E21FF1F87956E9422709EE0D442EA493DB30B1729D96B922`.
  The checkout advanced to `f70315486` during the replays (3-D
  reference changes). All batches used the same verified executable.
  DNA used a fresh process per trial. First calculation excludes import.
  Edit times include dispatch, calculation and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Open can
  include calculation and disk access. A warm-up CalculateFull preceded
  the timed full calculation. Excel times include COM calls.
* Workbook generation and value checks are outside calculation timers.
  The CSV gives microseconds and bytes. DNA peak private memory reached
  69.7 MiB including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
Each batch can run separately after defining the function. These commands
start a guarded private Excel session per paired batch. The capture used
one guarded session for all paired workbooks.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-LevelBatch($Id,$N,$M,$Shapes,$Workers=4){
    $pair=$Workers -eq 4
    ./tools/scale-suite/run.ps1 -LevelGrid -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/levels-$Id"
}
Invoke-LevelBatch grid '64,256,1024' '256,2048,8192' 'mix-array,mix-array-cut1,mix-plain,deep-array' 4
Invoke-LevelBatch depth '1024' '16384' 'mix-array,mix-array-cut1,mix-array-cut32,mix-array-cut512,mix-array-cut2048,mix-array-cut4096,mix-array-cut8191,mix-array-cut8192,mix-array-cut12288' 4
Invoke-LevelBatch largest '2048' '16384' 'mix-array,mix-array-cut1,deep-array,flat-array,mix-plain' 4
Invoke-LevelBatch forms '512' '64,8192' 'mix-array,mix-one,mix-cse,mix-plain,mix-spill,swap-array,climb-array,flat-array,deep-array,deep-one,deep-spill' 4
Invoke-LevelBatch spacing '1024' '4096' 'mix-array,mix-array-stride2,mix-array-stride4,mix-array-stride8,mix-array-stride16,mix-array-stride32,mix-array-stride64,mix-array-stride128,mix-array-stride512,mix-array-stride1024,mix-plain' 4
Invoke-LevelBatch packed '1024' '64,8192' 'mix-array-stride4,mix-array-pack4,mix-array-front4,mix-array-stride16,mix-array-pack16,mix-array-front16,mix-array-stride64,mix-array-pack64,mix-array-front64' 4
Invoke-LevelBatch cuts '128,512,2048' '4096' 'mix-array,mix-array-cut1,flat-array,deep-array' 4
Invoke-LevelBatch climb '128,512,2048,4096' '1' 'climb-array,climb-plain,climb-array-stride8,climb-array-pack8,mix-array' 4
Invoke-LevelBatch strides '1024' '256' 'mix-array-stride30,mix-array-stride31,mix-array-stride32,mix-array-stride33,mix-array-stride34,mix-array-stride35,mix-array-stride62,mix-array-stride63,mix-array-stride64,mix-array-stride65,mix-array-stride66' 4
Invoke-LevelBatch nearby '1024' '256' 'flat-array-stride20,flat-array-stride21,flat-array-stride22,flat-array-stride23,deep-array-stride20,deep-array-stride21,deep-array-stride22,deep-array-stride23,mix-array-stride21,mix-array-stride22,mix-plain' 4
Invoke-LevelBatch cost '1024' '256' 'mix-plain-work128,mix-array-work128,mix-array-stride32-work128,mix-array-stride33-work128,mix-array-stride63-work128,mix-array-stride64-work128,mix-array-pack64-work128,mix-array-front64-work128,deep-array-work128' 4
Invoke-LevelBatch threshold '126,127,128,129,130' '512' 'mix-array,mix-array-cut1,mix-plain,mix-array-stride32,deep-array-stride24' 4
Invoke-LevelBatch rotate '512,2048' '2048' 'mix-array,mix-array-cut1,swap-array,deep-array,mix-one,mix-cse' 4
Invoke-LevelBatch grid1 '64,256,1024' '256,8192' 'mix-array,mix-array-cut1,mix-plain,deep-array' 1
Invoke-LevelBatch largest1 '2048' '16384' 'mix-array,mix-array-cut1,deep-array,flat-array,mix-plain' 1
Invoke-LevelBatch largest2 '2048' '16384' 'mix-array,mix-array-cut1,deep-array,mix-plain' 2
Invoke-LevelBatch forms1 '512' '8192' 'mix-array,mix-one,mix-cse,mix-plain,mix-spill,swap-array,climb-array,flat-array,deep-array,deep-one,deep-spill' 1
Invoke-LevelBatch depth1 '1024' '16384' 'mix-array,mix-array-cut1,mix-array-cut4096,mix-array-cut8192,mix-array-cut12288' 1
Invoke-LevelBatch strides1 '1024' '256' 'mix-array-stride31,mix-array-stride32,mix-array-stride33,mix-array-stride63,mix-array-stride64,mix-array-stride65' 1
Invoke-LevelBatch nearby1 '1024' '256' 'flat-array-stride21,flat-array-stride22,deep-array-stride21,deep-array-stride22,mix-array-stride21,mix-array-stride22,mix-plain' 1
Invoke-LevelBatch cost1 '1024' '256' 'mix-plain-work128,mix-array-work128,mix-array-stride32-work128,mix-array-stride33-work128,mix-array-stride63-work128,mix-array-stride64-work128,mix-array-pack64-work128,mix-array-front64-work128,deep-array-work128' 1
Invoke-LevelBatch climb1 '512,2048,4096' '1' 'climb-array,climb-plain,mix-array' 1
```
