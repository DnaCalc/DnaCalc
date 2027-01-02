# Moving LAMBDA across LET assignments

[Generator](captures.ps1) · [Parameters](README.md#let-bindings-around-a-lambda) · [Medians and ranges](captures-8af206287.csv)

## Same callback, same inputs, same output

With 32,768 calls to a two-argument LAMBDA, defining it before or after
248 LET assignments gave repeat edit times of **63.86 and 192.12 ms** in DNA.
Excel took 7.46 and 6.92 ms. The two workbooks have the same
number of operations in the formula text. Each has only one formula
anchor and four output cells.

The test uses a chain of M assignments, each adding one to the previous
value starting at seed = A1. A REDUCE callback adds seed to an accumulator
N times. The formula checks both totals against their expected values
alongside a four-row sequence. Every assignment contributes to the result.
The callback never refers to any of the M names.

For example, with two assignments, the only change is the position of
the `fn` definition.

```excel
=LET(seed,A1,fn,LAMBDA(acc,item,acc+seed),v_1,seed+1,v_2,v_1+1,SEQUENCE(4)+REDUCE(0,SEQUENCE(8),fn)-8*seed+v_2-seed-2)+A1
=LET(seed,A1,v_1,seed+1,v_2,v_1+1,fn,LAMBDA(acc,item,acc+seed),SEQUENCE(4)+REDUCE(0,SEQUENCE(8),fn)-8*seed+v_2-seed-2)+A1
```

Tables show medians of three runs in milliseconds. Full is a full
recalculation. Repeat is the final A1 edit in 1 → 2 → 1 → 2. Parentheses
give requested DNA workers. A dash means no matching four-worker replay.

| Case | N | M | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fold-first` | 32768 | 1 | 56.70 | 7.04 | 54.60 | – | 7.59 |
| `fold-last` | 32768 | 1 | 63.20 | 6.84 | 68.46 | – | 7.03 |
| `sum-first` | 32768 | 1 | 65.15 | 8.04 | 63.40 | – | 8.06 |
| `sum-last` | 32768 | 1 | 66.29 | 9.09 | 67.55 | – | 8.60 |
| `fold-first` | 32768 | 248 | 59.76 | 7.89 | 63.86 | 58.22 | 7.46 |
| `fold-last` | 32768 | 248 | 207.05 | 7.70 | 192.12 | 193.52 | 6.92 |
| `sum-first` | 32768 | 248 | 62.71 | 8.63 | 65.81 | 63.16 | 8.14 |
| `sum-last` | 32768 | 248 | 191.89 | 9.33 | 200.26 | 207.85 | 8.22 |

In `sum`, MAP adds seed to each integer and SUM combines the results.
This changes the type of callback while keeping the four-cell output.
For `fold` at N = 32,768 and M = 248 the dispatch part of the repeat
edit took 0.11 and 0.11 ms.

With four workers requested, the same two REDUCE workbooks took
58.22 and 193.52 ms on repeat. This example uses one formula, so a
higher worker count need not produce more parallel work. The entire
one-worker repeat ranges were 60.15–73.73 ms and 183.01–227.14 ms.

## Calls and bindings varied independently

At 248 assignments, the extra time to run the later definition rose
from about 0.4 ms at 128 calls to 5.0 ms at 1,024, 33.4 ms at 8,192
and 128.3 ms at 32,768. Holding calls at 8,192 and moving from one
assignment to 248 took the late definition from 17.57 to 50.57 ms.
The early definition moved from 15.66 to 17.20 ms.

| Case | N | M | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fold-first` | 128 | 248 | 0.80 | 1.16 | 0.67 | – | 1.43 |
| `fold-last` | 128 | 248 | 1.14 | 2.53 | 1.06 | – | 1.36 |
| `fold-first` | 1024 | 248 | 2.45 | 1.44 | 2.64 | – | 1.80 |
| `fold-last` | 1024 | 248 | 7.51 | 1.36 | 7.68 | – | 1.56 |
| `fold-first` | 8192 | 1 | 16.72 | 2.94 | 15.66 | 14.46 | 2.72 |
| `fold-last` | 8192 | 1 | 17.76 | 2.33 | 17.57 | 15.81 | 2.93 |
| `fold-first` | 8192 | 32 | 14.00 | 2.52 | 17.02 | – | 3.16 |
| `fold-last` | 8192 | 32 | 22.00 | 2.99 | 22.36 | – | 3.01 |
| `fold-first` | 8192 | 124 | 14.51 | 4.26 | 18.69 | – | 3.16 |
| `fold-last` | 8192 | 124 | 34.16 | 2.93 | 36.95 | – | 2.79 |
| `fold-first` | 8192 | 248 | 17.04 | 2.91 | 17.20 | 17.45 | 2.82 |
| `fold-last` | 8192 | 248 | 52.24 | 2.69 | 50.57 | 47.77 | 2.78 |

## Moving only the definition

All the next files contain 248 assignments and 8,192 calls. `afterJ`
puts the definition just after assignment J. `inline` supplies the
same function directly to REDUCE. At M above 124 the test uses a nested
LET, with the same split regardless of callback position. The `edges`
batch also covers 120, 123, 124, 125, 126 and 128 total assignments. Crossing into the second LET showed
no corresponding jump. Defining the callback after 123, 124 or 125
assignments cost 33.02, 31.31 or 31.70 ms respectively. Over the
whole position sweep DNA ranged from 14.21 to 49.36 ms on repeat.
Excel medians stayed between 2.51 and 3.54 ms.

| Case | N | M | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fold-first` | 8192 | 248 | 14.19 | 2.64 | 14.21 | – | 2.51 |
| `fold-after1` | 8192 | 248 | 15.28 | 2.60 | 18.02 | – | 2.55 |
| `fold-after16` | 8192 | 248 | 16.95 | 2.92 | 18.48 | – | 3.12 |
| `fold-after32` | 8192 | 248 | 20.50 | 3.15 | 20.97 | – | 3.54 |
| `fold-after64` | 8192 | 248 | 23.07 | 3.04 | 24.46 | – | 3.18 |
| `fold-after123` | 8192 | 248 | 33.60 | 2.38 | 33.02 | – | 2.70 |
| `fold-after124` | 8192 | 248 | 31.69 | 2.58 | 31.31 | – | 2.53 |
| `fold-after125` | 8192 | 248 | 32.00 | 2.59 | 31.70 | – | 3.36 |
| `fold-after192` | 8192 | 248 | 42.19 | 2.54 | 37.60 | – | 2.74 |
| `fold-after247` | 8192 | 248 | 48.96 | 2.87 | 49.36 | – | 3.00 |
| `fold-last` | 8192 | 248 | 45.62 | 2.51 | 48.14 | – | 2.79 |
| `fold-inline` | 8192 | 248 | 56.98 | 2.94 | 44.76 | – | 2.60 |

## Large spills and controls

Each of the following formulas fills 4,096 cells. In `identity` the
callback only returns its argument. It does not even use seed. In
`vector` the adding callback takes the entire sequence in one call.
Even the identity callback went from 11.83 to 30.41 ms on repeat.
The single vector call stayed near 13 ms for both definitions.

| Case | N | M | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `map-first` | 4096 | 248 | 17.64 | 3.67 | 18.60 | 20.05 | 3.15 |
| `map-last` | 4096 | 248 | 33.39 | 2.64 | 32.20 | 36.95 | 3.04 |
| `identity-first` | 4096 | 248 | 11.82 | 2.58 | 11.83 | 11.13 | 2.41 |
| `identity-last` | 4096 | 248 | 31.50 | 2.25 | 30.41 | 27.05 | 2.64 |
| `vector-first` | 4096 | 248 | 12.95 | 2.21 | 13.52 | 14.69 | 2.35 |
| `vector-last` | 4096 | 248 | 13.31 | 2.30 | 13.16 | 14.88 | 2.62 |

These variants change the caller. `rows` and `cols` pass single-element
rows or columns. `make` uses MAKEARRAY. `scan` returns the successive
totals and `reduce` checks the final total alongside an N-row sequence.

| Case | N | M | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `rows-first` | 2048 | 248 | 12.20 | 2.83 | 11.76 | – | 3.32 |
| `rows-last` | 2048 | 248 | 21.19 | 3.23 | 21.50 | – | 3.17 |
| `cols-first` | 2048 | 248 | 13.05 | 2.83 | 12.29 | – | 3.31 |
| `cols-last` | 2048 | 248 | 23.17 | 3.13 | 20.82 | – | 3.35 |
| `scan-first` | 2048 | 248 | 9.48 | 2.02 | 10.04 | – | 2.37 |
| `scan-last` | 2048 | 248 | 18.67 | 2.31 | 18.43 | – | 2.50 |
| `reduce-first` | 2048 | 248 | 10.53 | 1.87 | 9.91 | – | 2.22 |
| `reduce-last` | 2048 | 248 | 18.29 | 2.12 | 17.88 | – | 2.32 |
| `make-first` | 2048 | 248 | 8.61 | 1.99 | 8.71 | – | 2.46 |
| `make-last` | 2048 | 248 | 17.31 | 1.92 | 18.32 | – | 2.23 |

## What is bound to the names

Here N and M stay fixed. `text` appends a character at each step and
uses the final length. `blockK` increments a K-row array each time and
takes the first element of the last array. The largest version handles
126,976 array elements across all bindings before REDUCE. The base cost
rose for both placements, but the extra repeat cost for defining the
callback last was 17.43 ms at 512 rows and 21.06 ms at 16 rows. The
penalty did not grow in proportion to array height.

| Case | N | M | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fold-first` | 4096 | 248 | 7.77 | 3.00 | 8.36 | – | 2.04 |
| `fold-last` | 4096 | 248 | 27.63 | 2.14 | 25.94 | – | 2.34 |
| `fold-first-text` | 4096 | 248 | 7.75 | 2.46 | 7.38 | 7.81 | 2.18 |
| `fold-last-text` | 4096 | 248 | 30.65 | 1.85 | 29.05 | 34.71 | 2.06 |
| `fold-first-block1` | 4096 | 248 | 8.51 | 2.12 | 7.94 | – | 2.31 |
| `fold-last-block1` | 4096 | 248 | 30.78 | 2.02 | 30.87 | – | 2.43 |
| `fold-first-block16` | 4096 | 248 | 10.76 | 2.67 | 10.26 | – | 2.44 |
| `fold-last-block16` | 4096 | 248 | 32.45 | 2.36 | 31.32 | – | 2.34 |
| `fold-first-block128` | 4096 | 248 | 22.25 | 3.54 | 22.25 | 22.70 | 3.93 |
| `fold-last-block128` | 4096 | 248 | 43.93 | 3.40 | 43.15 | 43.26 | 3.71 |
| `fold-first-block512` | 4096 | 248 | 65.72 | 8.78 | 67.62 | – | 8.19 |
| `fold-last-block512` | 4096 | 248 | 90.02 | 8.23 | 85.05 | – | 7.78 |

## Why the position of a definition could matter

DNA's [compiler](../../crates/calc-fml/src/eval/compile.rs#L2220)
records how many local names are in scope at the LAMBDA definition.
The [closure](../../crates/calc-fml/src/eval/run.rs#L1823) captures
that entire slice of local values. On [entry to the callback](../../crates/calc-fml/src/eval/run.rs#L4307)
the evaluator iterates over those values, cloning each one into a
new local frame. With N calls after M assignments this loop can do
work proportional to N × M even when the callback uses none of those
M names. Moving the callback ahead of the assignments keeps only
seed in scope. This accounts for a possible source of extra work.
The timings do not count allocations or establish a deep copy of array
contents.

## Verification and reproduction

The 528 paired runs covered 176 settings across the
batches (174 distinct combinations of shape and size). A further
66 DNA runs requested four workers. Each DNA and Excel pair used a byte-identical
file. Across repetitions, worker counts and regeneration, all uncompressed
workbook parts matched by SHA-256. ZIP timestamps varied. Both engines produced the exact sequence
of row number + A1 on full calculation and on the change, restoration
and repeat. Excel checked the next cell was empty. DNA published one
anchor each time and checked the saved values both on reopening and
after recalculation. No navigation was timed.

* Windows, optimized native perf build from `8af206287`.
  SHA-256 `F8A616BCC6955564C4D641D3BAFE22C1DB14515D52F2D30744B14DCAFACDB048`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 13.9 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-CaptureBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Captures -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/captures-$Id"
}
Invoke-CaptureBatch grid '128,1024,8192' '1,32,124,248' 'fold-first,fold-last,sum-first,sum-last' 1
Invoke-CaptureBatch single '256,4096' '1,124,248' 'map-first,map-last,identity-first,identity-last,vector-first,vector-last' 1
Invoke-CaptureBatch edges '4096' '120,123,124,125,126,128' 'fold-first,fold-last' 1
Invoke-CaptureBatch position '8192' '248' 'fold-first,fold-after1,fold-after16,fold-after32,fold-after64,fold-after123,fold-after124,fold-after125,fold-after192,fold-after247,fold-last,fold-inline' 1
Invoke-CaptureBatch flavors '2048' '1,248' 'map-first,map-last,map-inline,rows-first,rows-last,cols-first,cols-last,scan-first,scan-last,reduce-first,reduce-last,make-first,make-last,identity-inline' 1
Invoke-CaptureBatch arrays '4096' '16,248' 'fold-first,fold-last,fold-first-text,fold-last-text,fold-first-block1,fold-last-block1,fold-first-block16,fold-last-block16,fold-first-block128,fold-last-block128,fold-first-block512,fold-last-block512' 1
Invoke-CaptureBatch large '16384,32768' '1,248' 'fold-first,fold-last,sum-first,sum-last' 1
Invoke-CaptureBatch grid4 '8192' '1,248' 'fold-first,fold-last,sum-first,sum-last' 4
Invoke-CaptureBatch single4 '4096' '248' 'map-first,map-last,identity-first,identity-last,vector-first,vector-last' 4
Invoke-CaptureBatch large4 '32768' '248' 'fold-first,fold-last,sum-first,sum-last' 4
Invoke-CaptureBatch arrays4 '4096' '248' 'fold-first-text,fold-last-text,fold-first-block128,fold-last-block128' 4
```
