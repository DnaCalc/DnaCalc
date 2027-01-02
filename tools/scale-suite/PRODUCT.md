# SUMPRODUCT and sparse ranges

Two costs show up on repeated A1 edits. All results matched exactly.

* **Many references.** With 256 formulas reading 254 short data ranges,
  DNA took 208.21 ms versus 81.62 ms in Excel. Reusing the same range
  for the last 253 arguments cut DNA to 100.29 ms. Excel took 80.87 ms.
  [The text control](#many-short-reads) keeps only one numeric row.
* **Row placement.** With eight formulas and 254 long data ranges, moving
  the extra values into disjoint rows raised DNA from 16.62 to 51.32 ms
  (3.1×). Excel took 93.41 and 92.60 ms respectively. DNA was faster
  in both layouts. The formulas, range lengths, used extent, numbers
  per column and outputs were identical across this pair.

[Generator](product.ps1) · [Parameters](README.md#sparse-sumproduct) ·
[All medians and ranges](product-d7d1814c2.csv)

## Why row placement matters

N formulas in B calculate `SUMPRODUCT(mask, data1, …, dataK) + ROW()`.
Each argument spans M + 1 rows. The mask in A is empty except for A1.
Each data column starts with 1. Distribute M more ones among K columns
so each has M/K additional entries. Pack puts those entries in the same
rows. Spread gives each column its own block. Only row one can contribute.

The [factor reader](../../crates/calc-func/src/catalogue/aggregate.rs#L782)
collects numeric offsets, including zeros. The
[merge loop](../../crates/calc-func/src/catalogue/aggregate.rs#L751)
scans all K + 1 lists for the next occupied offset, then walks all
lists again, including exhausted lists. A missing mask entry stops
multiplication but both scans still run. For U distinct numeric row
offsets this costs roughly 2 × (K + 1) × U list visits per formula.
This identifies work in one part of calculation. It does not attribute
all elapsed time to the loop.

### Increasing both data size and factor count

Here N = 8 and M = 32K. The number of input numbers grows linearly
with K. Pack has U = 33 and spread has U = 32K + 1. That makes the
loop's visit count linear for pack and quadratic for spread over this
family. At K = 254 the two cases require 16,830 and 4,145,790 visits
per formula, excluding the final search. The declared range area
also grows quadratically in **both** cases. Spread text keeps the
disjoint layout but replaces the extras with x, so U falls to 1.

Times below are medians in milliseconds over three trials per setting.
The first table shows repeat edits. Repeat is the final A1 change in 1 → 2 → 1 → 2. DNA uses one worker
unless marked (4). A dash indicates no replay.

| K | M | DNA packed | DNA spread | DNA spread text | Excel packed | Excel spread | Excel spread text |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 256 | 0.79 | 0.69 | 0.66 | 1.58 | 1.51 | 1.58 |
| 16 | 512 | 1.08 | 1.03 | 0.98 | 1.85 | 1.96 | 1.74 |
| 32 | 1024 | 2.54 | 2.77 | 1.91 | 2.94 | 2.87 | 3.82 |
| 64 | 2048 | 2.98 | 6.14 | 3.28 | 7.37 | 8.13 | 7.00 |
| 128 | 4096 | 7.17 | 14.60 | 5.25 | 23.70 | 24.96 | 24.19 |
| 192 | 6144 | 8.80 | 30.12 | 7.50 | 52.76 | 54.94 | 52.75 |
| 254 | 8128 | 16.62 | 51.32 | 13.42 | 93.41 | 92.60 | 90.27 |

### Holding size and argument count fixed

At K = 128, M = 4096, place the entries in G blocks of 32 rows each,
shared by K/G data columns. U = 1 + 32G goes from 33 to 4097.
The intersection remains one row. The individual timings are noisy.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `product-pack-k128` | 32 | 4096 | 40.15 | 81.87 | 41.64 | – | 82.77 |
| `product-group2-k128` | 32 | 4096 | 43.55 | 86.22 | 43.82 | – | 83.22 |
| `product-group4-k128` | 32 | 4096 | 47.09 | 82.91 | 44.71 | – | 86.04 |
| `product-group8-k128` | 32 | 4096 | 49.90 | 82.54 | 52.66 | – | 82.82 |
| `product-group16-k128` | 32 | 4096 | 38.45 | 86.54 | 51.40 | – | 83.23 |
| `product-group32-k128` | 32 | 4096 | 36.59 | 84.21 | 47.37 | – | 81.09 |
| `product-group64-k128` | 32 | 4096 | 57.66 | 83.43 | 66.85 | – | 80.76 |
| `product-spread-k128` | 32 | 4096 | 90.29 | 83.27 | 97.08 | – | 84.13 |

### Numeric zeros, text and mask order

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `product-pack-k128` | 16 | 8192 | 28.22 | 93.31 | 33.54 | 17.92 | 92.41 |
| `product-spread-k128` | 16 | 8192 | 84.20 | 87.11 | 81.17 | 47.58 | 86.92 |
| `product-pack-k128-zero` | 16 | 8192 | 20.39 | 86.21 | 19.91 | – | 86.89 |
| `product-spread-k128-zero` | 16 | 8192 | 66.53 | 87.11 | 73.75 | – | 86.86 |
| `product-pack-k128-text` | 16 | 8192 | 22.78 | 88.39 | 23.84 | – | 97.56 |
| `product-spread-k128-text` | 16 | 8192 | 18.60 | 91.53 | 16.70 | – | 91.20 |
| `product-pack-k128-last` | 16 | 8192 | 44.11 | 88.13 | 37.17 | – | 86.19 |
| `product-spread-k128-last` | 16 | 8192 | 55.63 | 92.78 | 52.15 | – | 91.60 |
| `product-spread-k128` | 16 | 8192 | 53.98 | 91.71 | 79.13 | – | 90.16 |
| `product-pack-k128` | 16 | 8192 | 17.96 | 90.11 | 19.07 | – | 90.62 |

Moving the mask last allows extra multiplications in the packed case.
Zeros still take part in the merge. Text retains the occupied worksheet
cells but removes those offsets from the numeric lists. The focused
batch repeats the numeric comparison with reversed layout order.

## Is it just the number of distinct references?

Stack puts all M extra values in C. Every other data range contains
only its leading 1. Repeat uses the same D range for all K − 1 of
those arguments. This keeps the same numeric lists while reducing the
number of distinct data ranges to two.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `product-stack-k4` | 16 | 8192 | 13.07 | 4.58 | 14.30 | – | 4.54 |
| `product-stack-k16` | 16 | 8192 | 12.24 | 13.82 | 13.64 | – | 13.34 |
| `product-stack-k64` | 16 | 8192 | 29.20 | 45.56 | 22.78 | – | 45.88 |
| `product-stack-k128` | 16 | 8192 | 47.30 | 86.79 | 50.29 | 42.48 | 89.43 |
| `product-repeat-k4` | 16 | 8192 | 11.08 | 4.40 | 10.90 | – | 4.72 |
| `product-repeat-k16` | 16 | 8192 | 12.51 | 13.25 | 11.42 | – | 12.53 |
| `product-repeat-k64` | 16 | 8192 | 25.49 | 44.98 | 20.85 | – | 43.25 |
| `product-repeat-k128` | 16 | 8192 | 45.63 | 87.10 | 41.52 | 37.27 | 90.32 |
| `product-pack-k254` | 8 | 8128 | 18.47 | 94.50 | 16.62 | 13.47 | 93.41 |
| `product-spread-k254` | 8 | 8128 | 49.81 | 102.53 | 51.32 | 43.20 | 92.60 |
| `product-stack-k254` | 8 | 8128 | 36.19 | 97.06 | 36.01 | 31.02 | 94.43 |
| `product-stack-k254-text` | 8 | 8128 | 14.17 | 93.77 | 11.03 | 10.43 | 94.89 |
| `product-repeat-k254` | 8 | 8128 | 28.37 | 93.41 | 34.41 | – | 95.68 |

With a long numeric column C, reusing D still leaves the merge
visiting every offset. Even the repeated range costs
3.8×
as much at K = 128 as at K = 4 on the DNA repeat edit.

### Many short reads

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `product-stack-k2-text` | 256 | 254 | 8.30 | 1.64 | 8.16 | – | 1.85 |
| `product-stack-k127-text` | 256 | 254 | 103.96 | 40.65 | 85.28 | – | 40.43 |
| `product-stack-k254-text` | 256 | 254 | 200.98 | 83.93 | 208.21 | 207.50 | 81.62 |
| `product-repeat-k254-text` | 256 | 254 | 113.28 | 86.88 | 100.29 | 107.09 | 80.87 |
| `product-stack-k254` | 256 | 254 | 240.04 | 88.35 | 237.95 | 210.67 | 81.05 |
| `product-repeat-k254` | 256 | 254 | 128.57 | 83.33 | 121.60 | 133.64 | 81.18 |
| `product-stack-k128-text` | 128 | 128 | 44.00 | 5.88 | 42.04 | – | 8.62 |
| `product-stack-k8-text` | 128 | 128 | 4.41 | 1.64 | 4.30 | – | 1.83 |

With text in C below the first row, U = 1. Yet with 256 readers and
254 data arguments, DNA took
208.21 and 100.29 ms
for distinct ranges and a repeated range respectively. Excel took
81.62 and 80.87 ms.
DNA dispatch for the distinct ranges was only
0.23 ms.
The cost is also present on full calculation. Four workers gave little
relief here. This is a second effect that the offset count alone
cannot explain. These timings do not isolate range lookup from
argument preparation or dependency bookkeeping.


## Verification and reproduction

The 480 paired trials covered 160 batch settings and
154 distinct shape and size combinations. Four-worker replays added
39 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. DNA checked the saved values on reopening and after
recalculation. All five DNA publication counts matched N. No navigation was timed.

* Windows checkout `d7d1814c2` used the optimized native perf build
  from `02175f352`.
  The engine, SUMPRODUCT kernel and benchmark sources matched. Other changes including desktop, add-ins, host automation and table references were outside this workload.
  SHA-256 `83C8533657DBD8A441695B1CFA3CA30FC2BBC0EBC9986437D499EB8F508B1A48`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 33.8 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-ProductBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Criteria -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/product-$Id"
}
Invoke-ProductBatch grid '4,16' '512,2048,8192' 'product-pack-k8,product-spread-k8,product-pack-k32,product-spread-k32,product-pack-k128,product-spread-k128' 1
Invoke-ProductBatch overlap '32' '4096' 'product-pack-k128,product-group2-k128,product-group4-k128,product-group8-k128,product-group16-k128,product-group32-k128,product-group64-k128,product-spread-k128' 1
Invoke-ProductBatch factors '16' '512,8192' 'product-stack-k2,product-stack-k4,product-stack-k8,product-stack-k16,product-stack-k32,product-stack-k64,product-stack-k128,product-repeat-k4,product-repeat-k16,product-repeat-k64,product-repeat-k128' 1
Invoke-ProductBatch contents '16' '8192' 'product-pack-k128-zero,product-spread-k128-zero,product-stack-k128-zero,product-pack-k128-text,product-spread-k128-text,product-stack-k128-text,product-pack-k128-last,product-spread-k128-last,product-stack-k128-last,product-repeat-k128-last' 1
Invoke-ProductBatch slope '128' '128,256,512,1024' 'product-stack-k8,product-stack-k16,product-stack-k32,product-stack-k64,product-stack-k128,product-stack-k128-text,product-stack-k8-text' 1
Invoke-ProductBatch limit '8' '8128' 'product-pack-k254,product-spread-k254,product-stack-k254,product-pack-k254-text,product-spread-k254-text,product-stack-k254-text,product-stack-k254-last,product-repeat-k254' 1
Invoke-ProductBatch diagonal8 '8' '256' 'product-spread-k8,product-pack-k8,product-spread-k8-text,product-pack-k8-text' 1
Invoke-ProductBatch diagonal16 '8' '512' 'product-spread-k16,product-pack-k16,product-spread-k16-text,product-pack-k16-text' 1
Invoke-ProductBatch diagonal32 '8' '1024' 'product-spread-k32,product-pack-k32,product-spread-k32-text,product-pack-k32-text' 1
Invoke-ProductBatch diagonal64 '8' '2048' 'product-spread-k64,product-pack-k64,product-spread-k64-text,product-pack-k64-text' 1
Invoke-ProductBatch diagonal128 '8' '4096' 'product-spread-k128,product-pack-k128,product-spread-k128-text,product-pack-k128-text' 1
Invoke-ProductBatch diagonal192 '8' '6144' 'product-spread-k192,product-pack-k192,product-spread-k192-text,product-pack-k192-text' 1
Invoke-ProductBatch focused '16' '8192' 'product-spread-k128,product-stack-k128,product-pack-k128,product-spread-k128-text,product-stack-k128-text,product-pack-k128-text' 1
Invoke-ProductBatch short '16,64,256' '254' 'product-stack-k2-text,product-stack-k127-text,product-stack-k254-text,product-repeat-k254-text,product-stack-k254,product-repeat-k254' 1
Invoke-ProductBatch grid4 '16' '8192' 'product-pack-k128,product-spread-k128' 4
Invoke-ProductBatch factors4 '16' '8192' 'product-stack-k8,product-stack-k128,product-repeat-k128' 4
Invoke-ProductBatch limit4 '8' '8128' 'product-pack-k254,product-spread-k254,product-stack-k254,product-stack-k254-text' 4
Invoke-ProductBatch short4 '256' '254' 'product-stack-k254-text,product-repeat-k254-text,product-stack-k254,product-repeat-k254' 4
```
