# INDEX with two arrays of positions

[Generator](pick.ps1) · [Parameters](README.md#selecting-rows-and-columns-with-array-indices) · [Medians and ranges](pick-a0fcdf7bf.csv)

## One INDEX call on a rectangle

One formula asks for 4,096 values from a calculated 128 × 128 array.
The row and column numbers are themselves arrays. They ask for just
three source rows and two source columns across both states of A1.

* On a repeat edit, **DNA took 116.96 ms**. Passing the same
  INDEX call a 3 × 2 corner taken from the same array took **19.00 ms**.
  Both formulas construct all 16,384 numbers and publish all 4,096 results.
  Excel took 5.18 and 4.92 ms respectively.
* Selecting columns then rows took 15.45 ms in DNA. Neither this
  expression nor INDEX requires the author to know the requested corner
  in advance. Both work for indices spread throughout the array.
* In `pick-flip`, A1 selects the small input at 1 and the full input at 2.
  In the **same workbook**, DNA took 120.79 ms on edit, 20.40 ms on
  restore and 134.52 ms on repeat. Dispatch on repeat took 0.14 ms.

The following example is the untrimmed case. Replace the first argument
of INDEX with `TAKE(src,3,2)` for the trimmed case or replace the call
with `CHOOSEROWS(CHOOSECOLS(src,across),pos)` to select columns first.

```excel
=LET(src,SEQUENCE(128,128),pos,MOD(SEQUENCE(256)-1,2)+$A$1,across,MOD(SEQUENCE(1,16)-1,2)+1,SEQUENCE(4096)+TOCOL(INDEX(src,pos,across)-((pos-1)*128+across)))+$A$1
```

N is the count of requested rows and M the source height. In the case
names, w gives source width W and tile gives requested width Q. Times
are medians in milliseconds over three trials. Repeat is the last edit
in A1 = 1 → 2 → 1 → 2. Parentheses give DNA worker count. The CSV labels
N and M as steps and length. Compare within each engine first. The engines
ran separately and system load varied.

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pick-index-w128-tile16` | 256 | 128 | 4096 | 115.65 | 4.79 | 116.96 | 106.80 | 5.18 |
| `pick-trim-w128-tile16` | 256 | 128 | 4096 | 18.26 | 4.87 | 19.00 | 17.26 | 4.92 |
| `pick-rows-w128-tile16` | 256 | 128 | 4096 | 18.66 | 6.31 | 17.10 | 15.89 | 4.61 |
| `pick-cols-w128-tile16` | 256 | 128 | 4096 | 15.37 | 3.41 | 15.45 | 14.31 | 3.85 |
| `pick-flip-w128-tile16` | 256 | 128 | 4096 | 20.54 | 5.36 | 134.52 | 102.52 | 4.49 |

## Increasing all four dimensions

These formulas advance through the source instead of alternating between
two positions. For a side length S, the source has S × S values and the
result has S × (S/4). A1 moves the requested rows by one. Even in the
largest case, no LAMBDA, MAP, REDUCE or second formula is involved.

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pick-index-w16-tile4-sweep` | 16 | 16 | 64 | 0.67 | 1.14 | 0.57 | – | 1.43 |
| `pick-cols-w16-tile4-sweep` | 16 | 16 | 64 | 0.79 | 2.55 | 0.53 | – | 2.54 |
| `pick-rows-w16-tile4-sweep` | 16 | 16 | 64 | 0.80 | 1.11 | 0.60 | – | 1.44 |
| `pick-index-w32-tile8-sweep` | 32 | 32 | 256 | 2.24 | 1.04 | 2.28 | – | 1.70 |
| `pick-cols-w32-tile8-sweep` | 32 | 32 | 256 | 1.37 | 0.99 | 1.97 | – | 1.23 |
| `pick-rows-w32-tile8-sweep` | 32 | 32 | 256 | 1.37 | 0.92 | 1.76 | – | 1.26 |
| `pick-index-w64-tile16-sweep` | 64 | 64 | 1024 | 10.40 | 1.67 | 8.75 | – | 1.97 |
| `pick-cols-w64-tile16-sweep` | 64 | 64 | 1024 | 3.68 | 1.89 | 3.58 | – | 2.46 |
| `pick-rows-w64-tile16-sweep` | 64 | 64 | 1024 | 4.29 | 2.11 | 3.96 | – | 2.18 |
| `pick-index-w128-tile32-sweep` | 128 | 128 | 4096 | 115.75 | 3.68 | 121.87 | 132.11 | 4.87 |
| `pick-cols-w128-tile32-sweep` | 128 | 128 | 4096 | 16.65 | 2.98 | 13.62 | 14.83 | 3.60 |
| `pick-rows-w128-tile32-sweep` | 128 | 128 | 4096 | 19.74 | 3.27 | 16.03 | 15.46 | 3.34 |

Doubling S from 64 to 128 quadrupled both source and result size. DNA
repeat time grew by 13.9× for INDEX and 3.8× when selecting columns first.
Excel's INDEX times at these two sizes were 1.97 and 4.87 ms.

A second one-worker DNA run includes intermediate sizes and repeats
the endpoints with identical workbook parts.

| Side | Source values | Outputs | INDEX full | Columns first full | INDEX repeat | Columns first repeat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 4,096 | 1,024 | 12.86 | 5.33 | 12.82 | 4.98 |
| 72 | 5,184 | 1,296 | 18.86 | 6.91 | 15.58 | 7.47 |
| 80 | 6,400 | 1,600 | 22.23 | 7.91 | 18.29 | 7.00 |
| 88 | 7,744 | 1,936 | 33.13 | 9.03 | 31.42 | 8.36 |
| 96 | 9,216 | 2,304 | 42.95 | 13.08 | 58.82 | 10.76 |
| 104 | 10,816 | 2,704 | 74.10 | 14.36 | 64.09 | 12.86 |
| 112 | 12,544 | 3,136 | 84.21 | 14.20 | 73.99 | 15.62 |
| 120 | 14,400 | 3,600 | 101.82 | 16.99 | 106.11 | 15.41 |
| 128 | 16,384 | 4,096 | 133.18 | 18.88 | 140.29 | 18.44 |

On this repeat sweep the 64 to 128 change cost 10.9× for INDEX and
3.7× for the columns-first control. The absolute timings moved
between runs. The separation persisted across the intermediate sizes.

### Varying one dimension at a time

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pick-index-w128-tile8` | 16 | 8 | 128 | 1.52 | 2.57 | 1.69 | – | 5.39 |
| `pick-index-w128-tile8` | 256 | 8 | 2048 | 12.00 | 3.97 | 13.06 | – | 3.44 |
| `pick-index-w128-tile8` | 16 | 256 | 128 | 15.11 | 4.75 | 15.35 | – | 5.30 |
| `pick-index-w128-tile8` | 256 | 256 | 2048 | 189.68 | 5.55 | 172.17 | – | 6.51 |
| `pick-trim-w128-tile8` | 16 | 8 | 128 | 1.13 | 7.89 | 1.23 | – | 4.79 |
| `pick-trim-w128-tile8` | 256 | 8 | 2048 | 12.24 | 3.27 | 11.52 | – | 4.16 |
| `pick-trim-w128-tile8` | 16 | 256 | 128 | 9.61 | 3.51 | 9.15 | – | 3.40 |
| `pick-trim-w128-tile8` | 256 | 256 | 2048 | 16.94 | 5.07 | 17.85 | – | 5.61 |
| `pick-index-w128-tile2` | 128 | 128 | 256 | 11.80 | 3.08 | 11.47 | – | 2.96 |
| `pick-index-w128-tile4` | 128 | 128 | 512 | 20.54 | 2.70 | 20.10 | – | 3.21 |
| `pick-index-w128-tile16` | 128 | 128 | 2048 | 66.75 | 4.66 | 58.64 | – | 4.28 |
| `pick-index-w128-tile32` | 128 | 128 | 4096 | 116.24 | 4.50 | 123.41 | – | 5.57 |

The first group varies N and M independently with W = 128 and Q = 8.
The second keeps the source and number of requested rows fixed and
changes only Q. Holding the result at 4,096 values, the 2,048 × 2 and
32 × 128 requests took 113.46 and 100.70 ms in DNA. The trimmed controls
took 23.88 and 17.20 ms.

## Adding columns never read by INDEX

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pick-index-w4` | 2048 | 128 | 2048 | 29.04 | 3.91 | 29.20 | – | 5.84 |
| `pick-index-w32` | 2048 | 128 | 2048 | 35.19 | 5.25 | 41.31 | – | 4.04 |
| `pick-index-w256` | 2048 | 128 | 2048 | 256.52 | 7.35 | 184.32 | – | 6.01 |
| `pick-cut-w4` | 2048 | 128 | 2048 | 39.95 | 4.97 | 18.59 | – | 4.09 |
| `pick-cut-w32` | 2048 | 128 | 2048 | 22.56 | 5.13 | 23.35 | – | 5.34 |
| `pick-cut-w256` | 2048 | 128 | 2048 | 30.63 | 8.10 | 28.57 | – | 6.86 |
| `pick-index-w1024` | 2048 | 32 | 2048 | 165.00 | 4.17 | 160.90 | 124.71 | 5.25 |
| `pick-index-w1024-row` | 2048 | 32 | 2048 | 130.25 | 4.99 | 120.65 | – | 4.92 |
| `pick-cut-w1024` | 2048 | 32 | 2048 | 27.63 | 3.96 | 24.32 | 19.64 | 5.32 |
| `pick-cut-w1024-row` | 2048 | 32 | 2048 | 18.78 | 4.80 | 20.80 | – | 5.29 |

Only column one is requested, even with 1,024 columns. The cut control
takes that entire column once, preserving all M rows. Turning the source
and requests sideways shows the cost also occurs with unused rows.
The `edge` batch tests first, last, constant and cycling indices, an
omitted column and an explicit vector of ones for the column.

## Sheet reference versus the same numbers in memory

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pick-index-w128-tile16-ref` | 256 | 128 | 4096 | 19.56 | 3.89 | 16.44 | 18.29 | 4.22 |
| `pick-index-w128-tile16-array` | 256 | 128 | 4096 | 128.56 | 4.85 | 118.21 | 124.41 | 6.16 |
| `pick-trim-w128-tile16-array` | 256 | 128 | 4096 | 25.46 | 4.66 | 26.69 | – | 4.48 |
| `pick-cols-w128-tile16-array` | 256 | 128 | 4096 | 23.64 | 4.46 | 21.83 | 28.38 | 4.73 |
| `pick-index-ref` | 2048 | 16384 | 2048 | 21.04 | 4.91 | 22.14 | 15.54 | 5.00 |
| `pick-index-array` | 2048 | 16384 | 2048 | 98.35 | 5.66 | 100.05 | 77.16 | 5.01 |
| `pick-trim-array` | 2048 | 16384 | 2048 | 34.61 | 8.33 | 29.94 | – | 6.37 |
| `pick-choose-array` | 2048 | 16384 | 2048 | 41.97 | 5.18 | 32.68 | 26.61 | 4.81 |
| `pick-index` | 4096 | 16384 | 4096 | 138.49 | 6.18 | 136.20 | 110.90 | 7.27 |
| `pick-trim` | 4096 | 16384 | 4096 | 34.42 | 9.23 | 35.70 | 29.90 | 6.45 |
| `pick-choose` | 4096 | 16384 | 4096 | 31.40 | 9.30 | 32.66 | 25.41 | 6.84 |

The sheet cases contain only the requested corner and the bottom right
cell. Adding zero to the sparse range converts blanks to zero and
produces an array. Trimming or selecting columns first still pays for
that conversion. On the same 128 × 128 input with only eight requested
rows, INDEX after conversion took 13.47 ms and trimmed INDEX took
11.48 ms in DNA. The gap widens as more rows are requested.
The final three cases use a generated column with no sheet data.

## A likely source of repeated work

The [array selection in INDEX](../../crates/calc-func/src/catalogue/lookup.rs#L2187)
does a direct element read for positive row and column numbers. The
[loop over result cells](../../crates/calc-fml/src/eval/run.rs#L3120)
can [invoke the function for each result](../../crates/calc-fml/src/eval/run.rs#L3253).
During that call the [argument check](../../crates/calc-fml/src/eval/run.rs#L2747)
can walk the entire numeric source looking for a callable value.
[Earlier experiments](CARRY.md) moved a function inside an array to
test this scan during explicit repetition. Here a single array-valued
INDEX exhibits similar behavior without an explicit loop. Selecting
[rows and columns in bulk](../../crates/calc-func/src/ported/dynamic_array_reshape_family.rs#L240)
changes how often the large source is passed to a function.

The data are consistent with work proportional to source area × output
area in addition to construction and publication. The measurements
cannot establish an asymptotic bound or isolate the share of time in
the argument check.


## Verification and reproduction

The 498 paired trials covered 166 batch settings and
166 distinct shape and size combinations. Four-worker replays added
69 DNA trials. The finer sweep added 54 one-worker DNA trials,
including 14 additional shape and size combinations. All regenerated
workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. Excel checked the cell after the
results was blank. DNA checked the saved values on reopening and after
recalculation. First and full publication counts matched the formula
anchor counts. No navigation was timed.

* Windows checkout `a0fcdf7bf` used the optimized native perf build
  from `02175f352`.
  Calculation and benchmark sources matched. Changes to the desktop title bar and the host proposal report were outside the measured paths.
  SHA-256 `83C8533657DBD8A441695B1CFA3CA30FC2BBC0EBC9986437D499EB8F508B1A48`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 31.8 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-PickBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Carry -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/pick-$Id"
}
Invoke-PickBatch vector '32,512,4096' '16,2048,16384' 'pick-index,pick-trim,pick-choose' 1
Invoke-PickBatch edge '2048' '16384' 'pick-index,pick-omit,pick-both,pick-index-same,pick-index-sweep,pick-index-tail,pick-choose-same,pick-choose-sweep,pick-choose-tail,pick-flip,pick-index-row,pick-trim-row,pick-choose-row,pick-both-row' 1
Invoke-PickBatch sheet '32,2048' '16384' 'pick-index-ref,pick-index-array,pick-trim-ref,pick-trim-array,pick-choose-ref,pick-choose-array,pick-omit-ref,pick-omit-array' 1
Invoke-PickBatch width '32,2048' '128' 'pick-index-w4,pick-index-w32,pick-index-w256,pick-trim-w4,pick-trim-w32,pick-trim-w256,pick-cut-w4,pick-cut-w32,pick-cut-w256' 1
Invoke-PickBatch cross '16,256' '8,256' 'pick-index-w128-tile8,pick-trim-w128-tile8,pick-rows-w128-tile8,pick-cols-w128-tile8' 1
Invoke-PickBatch tile '128' '128' 'pick-index-w128-tile2,pick-index-w128-tile4,pick-index-w128-tile16,pick-index-w128-tile32,pick-trim-w128-tile2,pick-trim-w128-tile4,pick-trim-w128-tile16,pick-trim-w128-tile32' 1
Invoke-PickBatch flip '256' '128' 'pick-index-w128-tile16,pick-trim-w128-tile16,pick-rows-w128-tile16,pick-cols-w128-tile16,pick-flip-w128-tile16' 1
Invoke-PickBatch wide '2048' '32' 'pick-index-w1024,pick-index-w1024-row,pick-cut-w1024,pick-cut-w1024-row,pick-trim-w1024,pick-trim-w1024-row,pick-both-w1024,pick-flip-w1024' 1
Invoke-PickBatch tall '256' '1024' 'pick-index-w32,pick-index-w32-row,pick-cut-w32,pick-trim-w32,pick-index-w32-tile8,pick-trim-w32-tile8,pick-cols-w32-tile8,pick-rows-w32-tile8' 1
Invoke-PickBatch keep '2048' '128' 'pick-index-w128-tile2,pick-trim-w128-tile2,pick-cols-w128-tile2,pick-rows-w128-tile2' 1
Invoke-PickBatch reverse '32' '128' 'pick-index-w128-tile128,pick-trim-w128-tile128,pick-cols-w128-tile128,pick-rows-w128-tile128' 1
Invoke-PickBatch probe '16' '16' 'pick-index-w8-tile4-ref,pick-index-w8-tile4-array,pick-trim-w8-tile4-ref,pick-cols-w8-tile4-ref,pick-rows-w8-tile4-array,pick-index-w8-tile4-sweep,pick-cols-w8-tile4-sweep,pick-rows-w8-tile4-sweep' 1
Invoke-PickBatch small '16' '16' 'pick-index-w16-tile4-sweep,pick-cols-w16-tile4-sweep,pick-rows-w16-tile4-sweep' 1
Invoke-PickBatch double '32' '32' 'pick-index-w32-tile8-sweep,pick-cols-w32-tile8-sweep,pick-rows-w32-tile8-sweep' 1
Invoke-PickBatch quad '64' '64' 'pick-index-w64-tile16-sweep,pick-cols-w64-tile16-sweep,pick-rows-w64-tile16-sweep' 1
Invoke-PickBatch eight '128' '128' 'pick-index-w128-tile32-sweep,pick-cols-w128-tile32-sweep,pick-rows-w128-tile32-sweep' 1
Invoke-PickBatch cells '8,256' '128' 'pick-index-w128-tile16-ref,pick-index-w128-tile16-array,pick-trim-w128-tile16-ref,pick-trim-w128-tile16-array,pick-flip-w128-tile16-array,pick-rows-w128-tile16-ref,pick-rows-w128-tile16-array,pick-cols-w128-tile16-ref,pick-cols-w128-tile16-array' 1
Invoke-PickBatch vector4 '4096' '16384' 'pick-index,pick-trim,pick-choose' 4
Invoke-PickBatch flip4 '256' '128' 'pick-index-w128-tile16,pick-trim-w128-tile16,pick-rows-w128-tile16,pick-cols-w128-tile16,pick-flip-w128-tile16' 4
Invoke-PickBatch wide4 '2048' '32' 'pick-index-w1024,pick-cut-w1024,pick-trim-w1024,pick-flip-w1024' 4
Invoke-PickBatch sheet4 '2048' '16384' 'pick-index-ref,pick-index-array,pick-choose-ref,pick-choose-array' 4
Invoke-PickBatch eight4 '128' '128' 'pick-index-w128-tile32-sweep,pick-cols-w128-tile32-sweep,pick-rows-w128-tile32-sweep' 4
Invoke-PickBatch cells4 '256' '128' 'pick-index-w128-tile16-ref,pick-index-w128-tile16-array,pick-cols-w128-tile16-array,pick-rows-w128-tile16-array' 4
foreach($n in 64,72,80,88,96,104,112,120,128){
    $suffix="w$n-tile$($n/4)-sweep"
    ./tools/scale-suite/run.ps1 -Carry -Readers $n -Inputs $n -Threads 1 `
        -Shapes "pick-index-$suffix,pick-cols-$suffix" -Runs 3 `
        -Seconds 20 -PrivateMiB 768 -Out "target/pick-ramp$n"
}
```
