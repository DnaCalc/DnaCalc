# Changing the order of references in a branch that never runs

[Generator](footprint.ps1) · [Parameters](README.md#dynamic-reads-beside-fixed-references) · [Medians and ranges](footprint-02175f352.csv)

Moving **one range** from first to last among 1,024 cell arguments
in an unused branch changed DNA's repeat edit time from
**25.78 to 51.22 ms**.
Excel took 12.84 and 12.87 ms. The active branch, the
4,096 calls to INDIRECT and the set of referenced cells stayed the
same. OFFSET and INDEX showed the same direction of change.

## The comparison

Here is the same swap with four rows and four arguments. Fill C with
ones, D with row numbers and E with row numbers plus one. Put either
formula in B1. Change A1 from 1 to 2, restore 1 and repeat the change.
Every result must equal its row number plus A1.

```excel
=IF(0,SUM(D1:E4,C1,C2,C3,C4),0)+MAP(SEQUENCE(4),LAMBDA(idx,INDIRECT("D"&idx)+0))+$A$1
=IF(0,SUM(C1,C2,C3,C4,D1:E4),0)+MAP(SEQUENCE(4),LAMBDA(idx,INDIRECT("D"&idx)+0))+$A$1
```

N is the number of output rows. M counts entries in the C list.
The generator groups them in SUMs of 128 to stay within the argument
limit. `atP` inserts D1:EN after P entries. At 1,024 entries, the
first and last SUM exchange which one contains the extra range.
The selected IF result is always zero.

Tables show medians of three trials in milliseconds. Repeat is the
last write to A1. Parentheses give requested DNA workers. A dash
means there was no four-worker replay. Every calculation and edit
published one DNA formula result, the B1 spill.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `offset-cells-at0` | 4096 | 1024 | 1 | 22.29 | 3.11 | 24.00 | 23.35 | 4.89 |
| `offset-cells-at128` | 4096 | 1024 | 1 | 32.45 | 3.53 | 30.79 | – | 3.65 |
| `offset-cells-at256` | 4096 | 1024 | 1 | 28.66 | 6.75 | 29.98 | – | 3.21 |
| `offset-cells-at512` | 4096 | 1024 | 1 | 39.56 | 3.81 | 32.48 | 29.62 | 3.26 |
| `offset-cells-at768` | 4096 | 1024 | 1 | 37.75 | 3.88 | 35.60 | – | 3.15 |
| `offset-cells-at1024` | 4096 | 1024 | 1 | 42.03 | 2.92 | 38.73 | 38.49 | 4.56 |
| `indirect-cells-at0` | 4096 | 1024 | 1 | 24.48 | 11.90 | 25.78 | 25.01 | 12.84 |
| `indirect-cells-at512` | 4096 | 1024 | 1 | 31.20 | 11.91 | 37.39 | – | 13.60 |
| `indirect-cells-at1024` | 4096 | 1024 | 1 | 46.25 | 13.19 | 51.22 | 39.26 | 12.87 |
| `index-cells-at0` | 4096 | 1024 | 1 | 33.37 | 4.50 | 23.61 | – | 4.79 |
| `index-cells-at1024` | 4096 | 1024 | 1 | 43.48 | 3.39 | 43.55 | – | 3.38 |

The single-worker ranges for the two INDIRECT positions were
21.31–26.16 and
35.43–55.76 ms. The four-worker
replays gave 25.01 and 39.26 ms.
For OFFSET the single-worker medians were 24.00 and 38.73 ms.
For INDEX they were 23.61 and 43.55 ms.

## Adding an extra reference can save time

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `offset-cells` | 8192 | 1024 | 1 | 112.89 | 8.14 | 108.99 | 102.49 | 6.70 |
| `offset-band` | 8192 | 1024 | 1 | 50.45 | 6.99 | 51.79 | 53.30 | 6.68 |
| `offset-cells-read` | 8192 | 1024 | 1 | 53.78 | 6.90 | 47.99 | 58.82 | 7.11 |
| `offset-cells-before` | 8192 | 1024 | 1 | 56.11 | 7.93 | 54.06 | 48.24 | 6.67 |
| `offset-cells-after` | 8192 | 1024 | 1 | 103.07 | 7.25 | 89.26 | 96.26 | 5.86 |
| `offset-cells-beside` | 8192 | 1024 | 1 | 102.57 | 6.41 | 126.87 | – | 6.29 |
| `offset-cells-k1` | 8192 | 1024 | 1 | 81.17 | 10.26 | 103.74 | 85.25 | 10.28 |
| `indirect-cells` | 8192 | 1024 | 1 | 97.07 | 26.44 | 108.66 | 92.07 | 26.24 |
| `indirect-band` | 8192 | 1024 | 1 | 45.50 | 32.56 | 50.72 | 45.34 | 27.76 |
| `indirect-cells-read` | 8192 | 1024 | 1 | 49.75 | 28.87 | 57.41 | – | 31.05 |
| `index-cells` | 8192 | 1024 | 1 | 71.52 | 7.99 | 65.71 | – | 7.78 |
| `index-band` | 8192 | 1024 | 1 | 43.21 | 6.36 | 44.15 | – | 6.05 |

* `cells` uses the inactive list. `band` replaces those individual
  references with one contiguous range in the same branch.
* `before` puts `IF(0,SUM(D1:E8192),0)` first. `after` adds the
  same term at the end. `beside` puts the term first but points it
  at F and G, which the callback never reads. Only D and E cover
  the cells selected by OFFSET.
* `read` actually sums both columns before MAP and subtracts the
  known total. Even this extra work took less time than omitting
  the range altogether. For the OFFSET pair the median dispatch
  portions were 0.25 and 0.51 ms.
  The difference was mostly after dispatch.

## Which dimension matters

For 4,096 OFFSET calls, increasing M from 256 to 512, 768 and 1,280
gave **31.51, 37.77, 44.09, 59.24 ms** in DNA. The single-range control
gave 25.93, 26.16, 26.21, 24.26 ms.
Excel gave 4.23, 4.04, 2.87, 2.81 ms with the list and
5.02, 3.13, 4.30, 3.23 ms with one range.
The workbooks in each pair contain identical literal cells.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `offset-cells` | 64 | 1024 | 1 | 1.53 | 1.17 | 1.24 | – | 1.34 |
| `offset-cells` | 512 | 1024 | 1 | 7.14 | 1.68 | 11.38 | – | 3.23 |
| `offset-cells` | 4096 | 1024 | 1 | 66.37 | 4.09 | 60.43 | 55.62 | 3.91 |
| `offset-band` | 64 | 1024 | 1 | 0.98 | 1.53 | 1.42 | – | 1.39 |
| `offset-band` | 512 | 1024 | 1 | 5.04 | 2.42 | 5.88 | – | 3.00 |
| `offset-band` | 4096 | 1024 | 1 | 39.98 | 3.92 | 40.71 | 24.56 | 3.95 |
| `indirect-cells` | 64 | 1024 | 1 | 1.91 | 2.10 | 1.74 | – | 1.62 |
| `indirect-cells` | 512 | 1024 | 1 | 12.54 | 3.39 | 12.10 | – | 3.70 |
| `indirect-cells` | 4096 | 1024 | 1 | 89.45 | 15.40 | 97.74 | 54.31 | 14.92 |
| `indirect-band` | 64 | 1024 | 1 | 0.83 | 2.06 | 0.83 | – | 2.48 |
| `indirect-band` | 512 | 1024 | 1 | 4.07 | 4.06 | 6.17 | – | 4.25 |
| `indirect-band` | 4096 | 1024 | 1 | 36.86 | 16.17 | 26.70 | 24.95 | 17.11 |
| `offset-cells-head1` | 4096 | 1024 | 1 | 59.64 | 3.04 | 55.57 | – | 3.67 |
| `offset-cells-head1024` | 4096 | 1024 | 1 | 47.10 | 3.38 | 51.49 | – | 3.56 |
| `offset-cells-head2048` | 4096 | 1024 | 1 | 43.77 | 3.14 | 44.93 | – | 3.29 |
| `offset-cells-head3072` | 4096 | 1024 | 1 | 36.06 | 3.31 | 37.02 | – | 3.00 |
| `offset-cells-head4095` | 4096 | 1024 | 1 | 25.18 | 3.23 | 27.19 | – | 3.92 |
| `offset-cells-head4096` | 4096 | 1024 | 1 | 26.04 | 3.40 | 25.82 | – | 3.30 |
| `indirect-cells-head1` | 4096 | 1024 | 1 | 58.12 | 12.69 | 50.06 | – | 13.69 |
| `indirect-cells-head2048` | 4096 | 1024 | 1 | 42.54 | 13.63 | 40.02 | – | 14.24 |
| `indirect-cells-head4096` | 4096 | 1024 | 1 | 24.11 | 16.88 | 23.38 | – | 12.06 |

`headH` includes only the first H rows of D and E in a leading
inactive reference. As more of the 4,096 targets fall inside that
rectangle, the repeat gets cheaper. The callback code is identical.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `offset-cells-k1` | 4096 | 1024 | 1 | 45.62 | 9.48 | 47.60 | – | 4.90 |
| `offset-cells-k8` | 4096 | 1024 | 1 | 45.66 | 7.06 | 46.41 | – | 5.02 |
| `offset-cells-k9` | 4096 | 1024 | 1 | 54.45 | 5.04 | 47.55 | – | 7.13 |
| `offset-cells-k10` | 4096 | 1024 | 1 | 54.57 | 6.96 | 50.14 | – | 6.06 |
| `offset-cells-k512` | 4096 | 1024 | 1 | 47.86 | 5.49 | 50.14 | – | 5.04 |
| `offset-cells-k2048` | 4096 | 1024 | 1 | 71.26 | 5.59 | 64.14 | – | 6.69 |
| `offset-cells-k4096` | 4096 | 1024 | 1 | 67.08 | 7.21 | 73.73 | – | 5.62 |
| `indirect-cells-k1` | 4096 | 1024 | 1 | 43.48 | 15.46 | 39.08 | – | 14.69 |
| `indirect-cells-k4096` | 4096 | 1024 | 1 | 80.11 | 15.30 | 85.47 | – | 13.06 |

`kK` cycles over K distinct targets using MOD and adjusts each
answer back to the row number. Compare within this batch because MOD
adds work of its own. The callback count stays at 4,096. The smallest
counts test the change from a short list to a set for distinct reads.
There is no clear timing step at nine or ten targets.

## Changing dependencies and accumulating a result

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `offset-cells-swap` | 4096 | 1024 | 1 | 65.91 | 3.29 | 67.54 | – | 3.64 |
| `offset-band-swap` | 4096 | 1024 | 1 | 38.69 | 3.58 | 36.56 | – | 3.52 |
| `indirect-cells-swap` | 4096 | 1024 | 1 | 72.84 | 14.37 | 78.74 | – | 14.43 |
| `indirect-band-swap` | 4096 | 1024 | 1 | 54.68 | 13.69 | 44.78 | – | 12.22 |
| `offset-cells-before-swap` | 4096 | 1024 | 1 | 31.71 | 4.17 | 33.26 | – | 4.03 |
| `indirect-cells-before-swap` | 4096 | 1024 | 1 | 39.01 | 15.73 | 42.89 | – | 14.59 |
| `fold-cells` | 4096 | 1024 | 1 | 87.98 | 4.46 | 71.65 | – | 4.61 |
| `fold-band` | 4096 | 1024 | 1 | 33.32 | 3.34 | 33.70 | – | 5.13 |
| `reduce-cells` | 4096 | 1024 | 1 | 62.67 | 14.52 | 64.61 | – | 13.32 |
| `reduce-band` | 4096 | 1024 | 1 | 26.46 | 13.35 | 28.30 | – | 14.46 |
| `fold-cells-swap` | 4096 | 1024 | 1 | 71.66 | 4.69 | 72.32 | – | 3.77 |
| `reduce-cells-swap` | 4096 | 1024 | 1 | 73.06 | 14.15 | 78.20 | – | 14.58 |
| `fold-cells-before` | 4096 | 1024 | 1 | 32.17 | 4.78 | 35.46 | – | 3.93 |
| `reduce-cells-before` | 4096 | 1024 | 1 | 32.03 | 14.48 | 30.66 | – | 13.31 |

`swap` reads D at A1 = 1 and E at A1 = 2. E contains the row
number plus one, so choosing a stale column fails the result check.
`fold` and `reduce` use REDUCE with OFFSET and INDIRECT respectively.
The callback adds one value to an accumulator. The outer formula
subtracts the expected sum and adds SEQUENCE(N). The difference
between a list and a single range persists even when only a single
total comes back from the callbacks.

## A short output with no LAMBDA

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `direct-sum` | 4 | 512 | 1 | 1.35 | 1.06 | 1.19 | 1.19 | 1.15 |
| `direct-total` | 4 | 512 | 1 | 0.31 | 1.02 | 0.30 | 0.42 | 1.73 |
| `direct-sum` | 4 | 1024 | 1 | 3.21 | 1.40 | 3.33 | 2.75 | 0.91 |
| `direct-total` | 4 | 1024 | 1 | 0.61 | 1.29 | 0.49 | 0.33 | 1.16 |
| `direct-sum` | 4 | 1280 | 1 | 3.81 | 1.20 | 3.65 | 4.27 | 1.22 |
| `direct-total` | 4 | 1280 | 1 | 0.50 | 1.10 | 0.44 | 0.47 | 1.05 |
| `direct-cells` | 4 | 1280 | 1 | 0.29 | 1.01 | 0.29 | 0.40 | 1.07 |
| `direct-band` | 4 | 1280 | 1 | 0.28 | 0.82 | 0.12 | 0.14 | 1.14 |

Here the active formula adds D1:D4 to a SUM of cells in C and
subtracts M. `direct-sum` lists the cells individually and
`direct-total` gives the same cells as one range. With only four
output rows, reading the whole list is already more expensive than
leaving it in the unused branch (`direct-cells`). The CSV includes
127, 128 and 129 arguments around the grouping boundary.

## Source leads

DNA records [distinct reads](../../crates/calc-engine/src/recalc.rs#L11361)
during evaluation. [The check for additional dependencies](../../crates/calc-engine/src/recalc.rs#L11451)
examines each recorded area. [The containment test](../../crates/calc-engine/src/recalc.rs#L11437)
walks the formula's existing prerequisites until a match. If that
fails it also searches the placed references. A range that covers all
the reads and comes first could therefore avoid repeated searches.
An earlier read of a whole range can also suppress recording of
individual cells inside it.

The measurements fit extra work growing with **distinct reads times
references searched**. The placement tests change how soon a match
is possible while keeping the active calculation fixed. The timings
include evaluation and publication and do not count the comparisons
directly. Some short runs were noisy. Compare within batches and
use the CSV ranges when assessing differences.


## Verification and reproduction

The 582 paired trials covered 194 batch settings and
194 distinct shape and size combinations. Four-worker replays added
111 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. Excel checked the cell after the
results was blank. DNA checked the saved values on reopening and after
recalculation. First and full publication counts matched the formula
anchor counts. No navigation was timed.

* Windows checkout `02175f352` used the optimized native perf build
  from `02175f352`.
  Engine and harness sources matched.
  SHA-256 `83C8533657DBD8A441695B1CFA3CA30FC2BBC0EBC9986437D499EB8F508B1A48`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 20.2 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for the paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-FootprintBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Footprint -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/footprint-$Id"
}
Invoke-FootprintBatch grid '64,512,4096' '1,128,1024' 'offset-cells,offset-band,indirect-cells,indirect-band,index-cells,identity-cells' 1
Invoke-FootprintBatch controls '4096' '1024' 'offset-repeat,offset-values,offset-sum,offset-total,indirect-repeat,indirect-values,indirect-sum,indirect-total,direct-sum,direct-total,identity-sum,index-band' 1
Invoke-FootprintBatch cover '4096' '1024' 'offset-cells-before,offset-cells-after,offset-cells-beside,offset-cells-read,offset-cells-late,offset-cells-wrong,indirect-cells-before,indirect-cells-after,indirect-cells-beside,indirect-cells-read,indirect-cells-late,indirect-cells-wrong,index-cells-before,index-cells-after' 1
Invoke-FootprintBatch cycle '4096' '1024' 'offset-cells-k1,offset-cells-k8,offset-cells-k9,offset-cells-k10,offset-cells-k64,offset-cells-k512,offset-cells-k2048,offset-cells-k4096,indirect-cells-k1,indirect-cells-k64,indirect-cells-k512,indirect-cells-k2048,indirect-cells-k4096' 1
Invoke-FootprintBatch swap '4096' '1024' 'offset-cells-swap,offset-band-swap,indirect-cells-swap,indirect-band-swap,index-cells-swap,offset-cells-before-swap,indirect-cells-before-swap,offset-cells-read-swap,indirect-cells-read-swap' 1
Invoke-FootprintBatch fold '4096' '1024' 'fold-cells,fold-band,reduce-cells,reduce-band,fold-cells-swap,reduce-cells-swap,fold-cells-before,reduce-cells-before' 1
Invoke-FootprintBatch order '4096' '1024' 'offset-cells-at0,offset-cells-at128,offset-cells-at256,offset-cells-at512,offset-cells-at768,offset-cells-at1024,indirect-cells-at0,indirect-cells-at512,indirect-cells-at1024,index-cells-at0,index-cells-at1024' 1
Invoke-FootprintBatch partial '4096' '1024' 'offset-cells-head1,offset-cells-head1024,offset-cells-head2048,offset-cells-head3072,offset-cells-head4095,offset-cells-head4096,indirect-cells-head1,indirect-cells-head2048,indirect-cells-head4096' 1
Invoke-FootprintBatch simple '4' '32,64,127,128,129,256,512,1024,1280' 'direct-sum,direct-total,direct-cells,direct-band' 1
Invoke-FootprintBatch ramp '4096' '256,512,768,1280' 'offset-cells,offset-band,indirect-cells,indirect-band' 1
Invoke-FootprintBatch large '8192' '1024' 'offset-cells,offset-band,offset-cells-read,offset-cells-before,offset-cells-after,offset-cells-beside,offset-cells-k1,indirect-cells,indirect-band,indirect-cells-read,index-cells,index-band' 1
Invoke-FootprintBatch grid4 '4096' '1024' 'offset-cells,offset-band,indirect-cells,indirect-band,index-cells,identity-cells' 4
Invoke-FootprintBatch cover4 '4096' '1024' 'offset-cells-before,offset-cells-after,offset-cells-read,indirect-cells-before,indirect-cells-after,indirect-cells-read' 4
Invoke-FootprintBatch order4 '4096' '1024' 'offset-cells-at0,offset-cells-at512,offset-cells-at1024,indirect-cells-at0,indirect-cells-at1024' 4
Invoke-FootprintBatch simple4 '4' '512,1024,1280' 'direct-sum,direct-total,direct-cells,direct-band' 4
Invoke-FootprintBatch large4 '8192' '1024' 'offset-cells,offset-band,offset-cells-read,offset-cells-before,offset-cells-after,offset-cells-k1,indirect-cells,indirect-band' 4
```
