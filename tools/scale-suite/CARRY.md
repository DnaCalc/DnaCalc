# Repeated queries on an unchanged array

[Generator](carry.ps1) · [Parameters](README.md#repeated-array-queries) · [Medians and ranges](carry-46f6a84f3.csv)

## A dimension query can cost as much as a lookup

A single formula creates an M-element numeric vector once in LET, runs
N steps of REDUCE and spills four integers. Each step adds
`ROWS(vec)-M` to the running total. The control computes that same
difference once in LET and adds the saved number on every step. Both
formulas also read the first element after the loop.

For **4,096 steps on 16,384 numbers**, the repeat edit took **109.23 and 10.03 ms**
in DNA (repeated and saved). For `INDEX(vec,1,1)` the corresponding
times were **127.32 and 9.87 ms**. Excel also paid heavily for the repeated
queries, taking 1310.17 and 6.99 ms for ROWS and 1416.96 and 4.30 ms for INDEX.
Excel was slower on the repeated queries at this size. Both engines have
room to reduce the work per query. Compare within each engine first,
since the two captures ran separately and system load varied.

Times below are medians in milliseconds across three trials. Repeat is
the final edit in A1 = 1 → 2 → 1 → 2. Parentheses give DNA worker count.
Every workbook has one formula. The CSV has all points including ranges,
dispatch, opening, saving and memory where available.

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fold-size` | 4096 | 16384 | 4 | 103.15 | 1549.21 | 109.23 | 93.87 | 1310.17 |
| `fold-size-flip` | 4096 | 16384 | 4 | 12.03 | 4.71 | 116.04 | 111.88 | 1255.98 |
| `fold-first` | 4096 | 16384 | 4 | 127.48 | 1395.06 | 127.32 | 103.08 | 1416.96 |
| `fold-cached` | 4096 | 16384 | 4 | 7.49 | 6.26 | 10.03 | 7.35 | 6.99 |
| `fold-once` | 4096 | 16384 | 4 | 7.99 | 9.17 | 9.87 | 7.87 | 4.30 |
| `fold-pick` | 4096 | 16384 | 4 | 122.90 | 1300.65 | 133.91 | 128.09 | 1149.93 |
| `fold-take` | 4096 | 16384 | 4 | 108.83 | 1300.21 | 118.81 | – | 1685.40 |
| `fold-plain` | 4096 | 16384 | 4 | 9.42 | 3.54 | 9.66 | – | 3.87 |

* `fold-size-flip` switches that query off at A1 = 1 and on at A1 = 2.
  The same DNA workbook took 106.88 ms on edit, 13.59 ms on restore
  and 116.04 ms on repeat. Repeat dispatch took 0.11 ms.
* `fold-pick` changes the selected index on every step, so reusing a
  single scalar cannot answer all of the requests. The same broad cost
  appears with one-cell TAKE, DROP and CHOOSEROWS and their horizontal
  counterparts (batch `select`). The [TAKE implementation](../../crates/calc-func/src/ported/dynamic_array_reshape_family.rs#L305)
  has only one output element to produce here.

## Varying the two dimensions separately

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fold-size` | 2048 | 16 | 4 | 4.96 | 3.66 | 4.98 | – | 2.44 |
| `fold-size` | 2048 | 2048 | 4 | 9.93 | 78.16 | 9.47 | – | 77.10 |
| `fold-size` | 2048 | 16384 | 4 | 65.66 | 663.54 | 69.73 | 59.15 | 588.77 |
| `fold-cached` | 2048 | 16 | 4 | 2.63 | 1.62 | 4.18 | – | 2.24 |
| `fold-cached` | 2048 | 2048 | 4 | 5.33 | 1.79 | 4.80 | – | 3.77 |
| `fold-cached` | 2048 | 16384 | 4 | 5.47 | 2.52 | 5.96 | 6.35 | 3.76 |
| `fold-size` | 32 | 16384 | 4 | 4.55 | 13.65 | 4.85 | – | 13.46 |
| `fold-cached` | 32 | 16384 | 4 | 3.96 | 2.29 | 3.99 | – | 2.27 |
| `fold-size` | 256 | 16384 | 4 | 13.12 | 73.29 | 13.07 | – | 75.46 |
| `fold-cached` | 256 | 16384 | 4 | 4.18 | 2.74 | 3.78 | – | 2.55 |
| `fold-size` | 4096 | 4096 | 4 | 30.28 | 398.73 | 27.21 | – | 429.50 |
| `fold-cached` | 4096 | 4096 | 4 | 5.32 | 2.96 | 6.46 | – | 3.13 |
| `fold-first` | 4096 | 4096 | 4 | 33.85 | 434.29 | 32.31 | – | 374.59 |
| `fold-size` | 8192 | 8192 | 4 | 91.83 | 1528.06 | 106.18 | – | 1499.34 |
| `fold-cached` | 8192 | 8192 | 4 | 10.63 | 9.99 | 11.69 | – | 9.46 |
| `fold-first` | 8192 | 8192 | 4 | 108.10 | 1303.73 | 130.45 | – | 1180.31 |

Doubling both dimensions from 4,096 to 8,192 multiplied DNA repeat time
by 3.90 for ROWS and 4.04 for INDEX, against 1.81 for saved ROWS.
These observations fit work proportional to N×M on top of setup and
loop costs. They do not establish a complexity bound. The longest vectors
were noisy. The three DNA repeat times for 1,024 queries of 65,536 values
spanned 140.84–522.10 ms for ROWS.

## Moving an unused function inside the vector

The [eager argument check](../../crates/calc-fml/src/eval/run.rs#L2747)
looks for a callable value by walking array elements in row-major order.
A numeric vector makes that check run to the end. To test this explanation,
join two sequences around a single `LAMBDA(x,x)` at position P. Neither
ROWS nor the first-element query needs the value at P. A number in the
same slot controls for moving the join between the two sequences.

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fold-size-fn2` | 4096 | 16384 | 4 | 62.75 | 1539.46 | 61.27 | 58.09 | 1508.57 |
| `fold-size-fn4096` | 4096 | 16384 | 4 | 70.56 | 1489.52 | 66.15 | – | 1515.78 |
| `fold-size-fn8192` | 4096 | 16384 | 4 | 85.28 | 1455.45 | 82.45 | 79.88 | 1423.13 |
| `fold-size-fn12288` | 4096 | 16384 | 4 | 96.70 | 1487.87 | 104.17 | – | 1339.42 |
| `fold-size-fn16383` | 4096 | 16384 | 4 | 108.36 | 1385.59 | 102.67 | 109.56 | 1567.91 |
| `fold-size-num2` | 4096 | 16384 | 4 | 97.98 | 1411.72 | 107.54 | 116.66 | 1429.39 |
| `fold-size-num16383` | 4096 | 16384 | 4 | 110.16 | 1499.50 | 117.46 | 94.92 | 1421.25 |
| `fold-first-fn2` | 4096 | 16384 | 4 | 69.94 | 1735.42 | 70.01 | – | 1401.92 |
| `fold-first-fn16383` | 4096 | 16384 | 4 | 117.41 | 1560.43 | 117.13 | – | 1392.87 |
| `fold-cached-fn2` | 4096 | 16384 | 4 | 10.51 | 7.61 | 10.92 | – | 6.17 |
| `fold-cached-fn16383` | 4096 | 16384 | 4 | 10.45 | 5.66 | 11.15 | – | 4.65 |

Moving the function from position 2 to 16,383 raised DNA repeat time
from 61.27 to 102.67 ms. The four-worker replay and a horizontal vector
with COLUMNS showed the same direction. Moving a number did not give a
consistent direction across worker settings. With the dimension saved,
both placements of the function cost about 11 ms. This supports a scan
sensitive to the position of the function. Finding a callable also
[changes dispatch](../../crates/calc-fml/src/eval/run.rs#L2832). The experiment
does not attribute the whole difference to that check or show how Excel
represents the interior value.

## Where else the cost appears

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fold-size-ref` | 4096 | 16384 | 4 | 12.68 | 3.45 | 10.83 | 9.01 | 6.04 |
| `fold-size-array` | 4096 | 16384 | 4 | 123.76 | 1345.56 | 123.32 | 118.59 | 1443.43 |
| `fold-cached-array` | 4096 | 16384 | 4 | 15.32 | 4.84 | 16.83 | 12.88 | 4.87 |
| `fold-first-ref` | 4096 | 16384 | 4 | 18.46 | 4.81 | 17.03 | 14.34 | 8.20 |
| `fold-first-array` | 4096 | 16384 | 4 | 121.07 | 1504.18 | 124.41 | 114.73 | 1648.55 |
| `carry-pass` | 2048 | 16384 | 16384 | 29.10 | 877.60 | 25.60 | – | 808.95 |
| `carry-guard` | 2048 | 16384 | 16384 | 30.02 | 921.80 | 28.26 | – | 800.82 |
| `carry-size` | 2048 | 16384 | 16384 | 78.33 | 1628.59 | 79.00 | – | 1485.28 |
| `carry-first` | 2048 | 16384 | 16384 | 80.55 | 1589.27 | 84.96 | – | 1518.51 |
| `map-size` | 2048 | 16384 | 2048 | 70.67 | 718.48 | 60.33 | – | 891.66 |
| `map-cached` | 2048 | 16384 | 2048 | 14.92 | 4.31 | 12.07 | – | 8.05 |
| `map-first` | 2048 | 16384 | 2048 | 80.52 | 786.81 | 66.39 | – | 794.57 |
| `map-once` | 2048 | 16384 | 2048 | 15.11 | 4.68 | 12.72 | – | 4.41 |
| `many-first` | 128 | 65536 | 4 | 52.19 | 199.18 | 57.92 | – | 177.24 |
| `many-once` | 128 | 65536 | 4 | 13.16 | 6.37 | 12.63 | – | 7.02 |
| `many-size` | 128 | 65536 | 4 | 42.34 | 215.45 | 42.70 | – | 208.98 |
| `many-cached` | 128 | 65536 | 4 | 13.18 | 6.75 | 14.28 | – | 5.96 |

* The same sparse D1:D16384, populated only at the ends, is either bound
  as a reference or converted to a numeric array with `+0`. Repeating
  ROWS on the reference took 10.83 ms in DNA. On the array it took
  123.32 ms, dropping to 16.83 ms when the dimension was saved.
  The latter two cases both pay for conversion.
* MAP reproduces the effect with N outputs. Even N separate terms in
  SUM (`many`) reproduce it without a callback. Compare within each
  family because their spill sizes differ.
* Passing the vector through REDUCE unchanged gives a baseline for
  testing its size or first value inside a true IF. The
  [accumulator clone](../../crates/calc-func/src/catalogue/lambda_helpers.rs#L553)
  can share [array storage](../../crates/calc-value/src/value.rs#L179).
  The `hold` batch adds alternatives that really do visit M values,
  including COUNT and adding zero to every element.

## Adding zero to the entire accumulator

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `carry-copy` | 128 | 64 | 64 | 6.99 | 2.82 | 7.73 | – | 3.65 |
| `carry-copy` | 128 | 512 | 512 | 53.70 | 5.54 | 54.93 | – | 6.10 |
| `carry-copy` | 128 | 2048 | 2048 | 240.23 | 18.25 | 236.15 | – | 20.70 |
| `carry-pass` | 128 | 2048 | 2048 | 3.78 | 10.18 | 4.42 | – | 7.80 |
| `carry-size` | 128 | 2048 | 2048 | 3.98 | 15.89 | 4.86 | – | 13.38 |
| `carry-count` | 128 | 2048 | 2048 | 6.57 | 17.17 | 6.64 | – | 17.35 |
| `carry-trim` | 128 | 2048 | 2048 | 47.82 | 27.86 | 62.67 | – | 29.35 |
| `carry-trim-row` | 128 | 2048 | 2048 | 30.97 | 31.24 | 28.37 | – | 29.62 |

The direction reverses for arithmetic on the whole accumulator.
With 128 steps and 2,048 values, adding zero at every step took
**236.15 ms in DNA versus 20.70 ms in Excel**.
Passing the same values through unchanged took 4.42 and 7.80 ms.
A fourfold increase from 512 to 2,048 values multiplied DNA's addition
time by 4.30. This points to a high cost per element. It is insufficient
evidence for a higher complexity class.

## Growing the result instead

| Case | N | M | Outputs | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `grow-append` | 16 | 256 | 4096 | 9.34 | 7.54 | 9.34 | – | 5.69 |
| `grow-append-row` | 16 | 256 | 4096 | 9.03 | 8.76 | 8.04 | – | 6.71 |
| `grow-flat` | 16 | 256 | 4096 | 6.14 | 2.79 | 5.61 | – | 4.08 |
| `grow-append` | 128 | 32 | 4096 | 32.77 | 19.46 | 35.52 | – | 19.35 |
| `grow-append-row` | 128 | 32 | 4096 | 22.46 | 20.91 | 17.13 | – | 19.95 |
| `grow-flat` | 128 | 32 | 4096 | 6.18 | 2.90 | 5.77 | – | 3.94 |
| `grow-append` | 512 | 8 | 4096 | 115.45 | 89.37 | 71.84 | 62.89 | 75.65 |
| `grow-front` | 512 | 8 | 4096 | 101.20 | 77.17 | 82.27 | 74.79 | 88.93 |
| `grow-append-row` | 512 | 8 | 4096 | 60.08 | 90.11 | 42.97 | 46.53 | 98.57 |
| `grow-front-row` | 512 | 8 | 4096 | 52.74 | 88.76 | 41.23 | 37.03 | 78.35 |
| `grow-flat` | 512 | 8 | 4096 | 6.29 | 3.07 | 6.28 | 5.69 | 2.61 |
| `grow-flat-row` | 512 | 8 | 4096 | 7.36 | 3.88 | 8.30 | 6.25 | 3.81 |

All these formulas produce the same 4,096 numbers. Increasing the number
of blocks from 16 to 512 grew DNA repeat time for appending from
9.34 to 71.84 ms. The direct SEQUENCE controls took 5.61 and 6.28 ms.
Here repeated [VSTACK](../../crates/calc-func/src/ported/dynamic_array_reshape_family.rs#L489)
or [HSTACK](../../crates/calc-func/src/ported/dynamic_array_reshape_family.rs#L794)
builds a growing result of 2M through NM values. The number of intermediate
elements grows quadratically with N at fixed block length M. Horizontal
cases transpose once for publication. These joins involve real repeated
construction, so they serve as a separate comparison for the small
queries above.


## Verification and reproduction

The 693 paired trials covered 231 batch settings and
227 distinct shape and size combinations. Four-worker replays added
78 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. Excel checked the cell after the
results was blank. DNA checked the saved values on reopening and after
recalculation. First and full publication counts matched the formula
anchor counts. No navigation was timed.

* Windows checkout `46f6a84f3` used the optimized native perf build
  from `02175f352`.
  Engine and benchmark sources matched. An unrelated change to desktop title bar behavior is outside these headless runs.
  SHA-256 `83C8533657DBD8A441695B1CFA3CA30FC2BBC0EBC9986437D499EB8F508B1A48`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 27.3 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used two guarded private sessions. The first reached its 900-second
batch limit after 340 completed trials. The second started at the first
unconfirmed workbook. Only complete, checked trials are included. The
session limit does not imply an individual calculation timed out.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-CarryBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Carry -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/carry-$Id"
}
Invoke-CarryBatch grid '32,256,2048' '16,2048,16384' 'fold-size,fold-cached,fold-first,fold-once,fold-plain' 1
Invoke-CarryBatch select '2048' '16384' 'fold-first,fold-last,fold-pick,fold-size,fold-take,fold-drop,fold-select,fold-cached,fold-once,fold-first-flip,fold-size-flip,fold-size-row,fold-pick-row,fold-take-row,fold-drop-row,fold-select-row' 1
Invoke-CarryBatch callers '2048' '16384' 'carry-pass,carry-guard,carry-size,carry-first,carry-size-flip,carry-pick,map-size,map-cached,map-pick,map-first,map-once,map-plain' 1
Invoke-CarryBatch fixed '4096' '16384' 'fold-size,fold-size-flip,fold-first,fold-cached,fold-once,fold-pick,fold-take,fold-plain' 1
Invoke-CarryBatch plain '8,128' '1024,16384,65536' 'many-first,many-once,many-size,many-cached' 1
Invoke-CarryBatch position '4096' '16384' 'fold-size-fn2,fold-size-fn4096,fold-size-fn8192,fold-size-fn12288,fold-size-fn16383,fold-size-num2,fold-size-num16383,fold-first-fn2,fold-first-fn16383,fold-cached-fn2,fold-cached-fn16383,fold-size-fn2-row,fold-size-fn16383-row' 1
Invoke-CarryBatch source '32,4096' '16384' 'fold-size-ref,fold-size-array,fold-cached-ref,fold-cached-array,fold-first-ref,fold-first-array,fold-once-ref,fold-once-array' 1
Invoke-CarryBatch square '256' '256' 'fold-size,fold-cached,fold-first,fold-once' 1
Invoke-CarryBatch sone '1024' '1024' 'fold-size,fold-cached,fold-first,fold-once' 1
Invoke-CarryBatch stwo '4096' '4096' 'fold-size,fold-cached,fold-first,fold-once' 1
Invoke-CarryBatch sthree '8192' '8192' 'fold-size,fold-cached,fold-first,fold-once' 1
Invoke-CarryBatch distance '1024' '65536' 'fold-size,fold-cached,fold-first,fold-once,fold-size-fn2,fold-size-fn65535' 1
Invoke-CarryBatch hold '128' '64,512,2048' 'carry-pass,carry-guard,carry-size,carry-count,carry-copy,carry-trim,carry-trim-row' 1
Invoke-CarryBatch grow '8,64,256,512' '1,8' 'grow-append,grow-front,grow-append-row,grow-front-row,grow-flat,grow-flat-row' 1
Invoke-CarryBatch chunk '16' '256' 'grow-append,grow-append-row,grow-flat' 1
Invoke-CarryBatch middle '128' '32' 'grow-append,grow-append-row,grow-flat' 1
Invoke-CarryBatch grid4 '2048' '16384' 'fold-size,fold-first,fold-cached,fold-once' 4
Invoke-CarryBatch fixed4 '4096' '16384' 'fold-size,fold-size-flip,fold-first,fold-cached,fold-once,fold-pick' 4
Invoke-CarryBatch position4 '4096' '16384' 'fold-size-fn2,fold-size-fn8192,fold-size-fn16383,fold-size-num2,fold-size-num16383' 4
Invoke-CarryBatch source4 '4096' '16384' 'fold-size-ref,fold-size-array,fold-cached-array,fold-first-ref,fold-first-array' 4
Invoke-CarryBatch grow4 '512' '8' 'grow-append,grow-front,grow-append-row,grow-front-row,grow-flat,grow-flat-row' 4
```
