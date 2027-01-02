# Asking which cells contain formulas gets expensive inside BYROW

[Generator](facts.ps1) · [Parameters](README.md#reading-formula-metadata) · [Medians and ranges](facts-e89f91945.csv)

On a sheet containing just A1 and one formula in B1, asking ISFORMULA
about **32,768 empty cells** inside BYROW took **1,098 ms** in DNA.
Splitting the very same calls among 256 spills took **145 ms**.
Excel took 14.54 and 5.66 ms respectively.
Checking the entire range with ISFORMULA once took 73 ms in DNA.
The [earlier INDIRECT case](TRACE.md) required many name lookups.
This one uses only a fixed reference to C and a built-in function.

Each time is a median in milliseconds across three trials. Repeat is the
final edit of A1 through 1 → 2 → 1 → 2. DNA used one worker unless
marked (4). Excel reported 16 calculation threads and includes COM.
Compare growth within each engine. The first four timing columns
below are DNA repeat times.

| N | BYROW | 128 per spill | ISBLANK | Whole range | Excel BYROW | Excel 128 per spill | Excel ISBLANK | Excel whole range |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1024 | 4.69 | 4.13 | 4.96 | 2.25 | 1.72 | 1.73 | 1.65 | 1.29 |
| 4096 | 27.75 | 16.41 | 19.08 | 7.98 | 3.13 | 1.86 | 3.61 | 3.21 |
| 8192 | 74.28 | 33.91 | 37.32 | 17.95 | 5.25 | 2.33 | 4.48 | 4.90 |
| 16384 | 226.60 | 73.12 | 69.20 | 34.30 | 8.93 | 3.34 | 7.59 | 5.30 |
| 24576 | 1027.56 | 191.86 | 229.87 | 122.98 | 12.47 | 4.08 | 9.82 | 7.93 |
| 32768 | 1098.32 | 144.72 | 151.88 | 72.87 | 14.54 | 5.66 | 12.56 | 9.49 |

## Reproduce the difference

Set A1 to 1 and leave column C empty. Put one of the following formulas
at a time in B1. Each should spill the row number plus A1. Set A1 to 2,
restore 1 and change it to 2 again. The last value should finish at 32,770.

```excel
=SEQUENCE(32768,1,1)+(BYROW($C$1:$C$32768,LAMBDA(line,IF(ISFORMULA(line),1,0)))-0)+$A$1
=SEQUENCE(32768,1,1)+(BYROW($C$1:$C$32768,LAMBDA(line,IF(ISBLANK(line),1,0)))-1)+$A$1
=SEQUENCE(32768,1,1)+(IF(ISFORMULA($C$1:$C$32768),1,0)-0)+$A$1
```

The first two use the same number of callbacks and return the same
values. A fourth control uses SUM on every one-cell row. The
`-b128` version of the first formula keeps all 32,768 calls and
starts a separate spill every 128 rows. Its first two ranges are
C1:C128 and C129:C256 and the corresponding sequences start at 1 and 129.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fact-by-empty` | 32768 | 32768 | 839.06 | 16.00 | 1098.32 | 947.25 | 14.54 |
| `fact-by-empty-b128` | 32768 | 32768 | 174.75 | 3.85 | 144.72 | 119.49 | 5.66 |
| `fact-raw-empty` | 32768 | 32768 | 75.47 | 8.51 | 72.87 | 65.28 | 9.49 |
| `fact-byblank-empty` | 32768 | 32768 | 151.75 | 13.83 | 151.88 | – | 12.56 |
| `fact-bycell-empty` | 32768 | 32768 | 132.48 | 11.83 | 142.50 | – | 11.86 |

The one-spill ISFORMULA repeats ranged from 986 to 1,336 ms. The
128-row blocks ranged from 142 to 194 ms. Median dispatch took
0.24 and 0.96 ms respectively. The single-spill full calculations
were noisier, including a 2,932 ms trial. Across 8,192 to 32,768
rows, repeat time grew about 15× in one spill and 4× with 128-row
blocks. These are observed ratios. The 24,576-row trials in particular
show substantial variation between runs with different worker counts.

Peak private memory did not grow in proportion to that timing gap.
At 32,768 outputs the median peaks after initial calculation were
19.61 MiB for one BYROW and 15.19 MiB for the blocks. Including checks
and save, the peaks were 53.25 and 57.81 MiB respectively.

## Check the jump at 24,576 rows

The first sweep showed a jump in all the DNA controls at 24,576 rows.
We repeated the one-worker comparison at 2,048-row intervals, checking
that all workbook parts matched the original cases at 24,576.
The repeat time for ISFORMULA at that point was
451.06 ms. The gap from the controls persisted.
The original spike alone is poor evidence for a threshold.

| N | DNA BYROW | DNA 128 per spill | DNA ISBLANK | Excel BYROW | Excel 128 per spill | Excel ISBLANK |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 20480 | 319.58 | 79.62 | 77.03 | 12.19 | 4.99 | 9.80 |
| 22528 | 354.47 | 82.47 | 88.60 | 11.23 | 4.27 | 10.97 |
| 24576 | 451.06 | 102.14 | 89.57 | 12.33 | 3.75 | 10.21 |
| 26624 | 519.92 | 99.67 | 117.55 | 13.84 | 4.72 | 11.94 |
| 28672 | 581.02 | 111.24 | 106.68 | 11.90 | 5.03 | 11.69 |

## Change the number of distinct cells

Use MAP over N indices with INDEX cycling through M positions in C.
For M = 2, every other callback asks about the same cell. With M = N
each cell is visited once. The C cells are empty in both cases.
The formula still publishes N values. Increasing M from 2 to 16,384
raised DNA repeat time for ISFORMULA from 133.91 to 327.85 ms.
With the 128-row spills it changed from 127.36 to 133.84 ms.
ROW and ISBLANK probe the
same references without asking for the formula status.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fact-kind-empty` | 16384 | 2 | 121.22 | 16.22 | 133.91 | – | 14.24 |
| `fact-kind-empty` | 16384 | 4096 | 156.11 | 15.42 | 169.64 | – | 14.40 |
| `fact-kind-empty` | 16384 | 16384 | 326.62 | 15.47 | 327.85 | – | 15.90 |
| `fact-kind-empty-b128` | 16384 | 2 | 114.20 | 4.58 | 127.36 | – | 4.02 |
| `fact-kind-empty-b128` | 16384 | 4096 | 134.20 | 3.52 | 154.69 | – | 3.78 |
| `fact-kind-empty-b128` | 16384 | 16384 | 136.96 | 3.50 | 133.84 | – | 3.65 |
| `fact-blank-empty` | 16384 | 2 | 155.52 | 14.09 | 133.72 | – | 14.07 |
| `fact-blank-empty` | 16384 | 4096 | 154.74 | 14.02 | 143.06 | – | 13.46 |
| `fact-blank-empty` | 16384 | 16384 | 151.32 | 13.23 | 195.23 | – | 14.96 |
| `fact-row-empty` | 16384 | 2 | 157.96 | 21.02 | 145.51 | – | 18.30 |
| `fact-row-empty` | 16384 | 4096 | 144.55 | 19.41 | 144.62 | – | 20.12 |
| `fact-row-empty` | 16384 | 16384 | 154.21 | 16.70 | 148.00 | – | 15.70 |

Switch between ISFORMULA and ISBLANK on the same 8,192 cells without
reopening. Pulse checks formula status at 1 and reverse checks it at 2.
Turn compares one ISFORMULA plus one FORMULATEXT call at 1 with
two ISFORMULA calls at 2.

| Method | Engine | Full (1) | Edit (2) | Restore (1) | Repeat (2) |
| --- | --- | ---: | ---: | ---: | ---: |
| pulse-empty | dna | 110.77 | 90.80 | 117.52 | 83.09 |
| pulse-empty | excel | 9.32 | 10.49 | 9.65 | 9.65 |
| reverse-empty | dna | 100.78 | 122.23 | 85.45 | 116.27 |
| reverse-empty | excel | 9.78 | 12.06 | 9.85 | 11.01 |
| turn-empty | dna | 299.95 | 207.73 | 292.26 | 210.10 |
| turn-empty | excel | 20.68 | 17.68 | 25.22 | 17.30 |

## Two questions per cell

At 12,288 rows, compare checking formula status twice (`bytwo`) with
checking status and the length of the formula text (`byboth`).
The workbook has no formulas in C. IFNA converts missing formula text
to a length of zero. Both cases use one BYROW callback per row. The
text operation itself also costs time, so compare each method with
its corresponding partitioned run. The same result appears with
MAP and INDEX. With 12,288 outputs and 12,288 positions, the pair of
questions took 659.26 ms in one spill and 230.84 ms in blocks.
With only 512 positions the same pair took 233.95 and 262.93 ms.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fact-by-empty` | 12288 | 12288 | 150.71 | 7.07 | 141.05 | – | 7.85 |
| `fact-bytext-empty` | 12288 | 12288 | 178.71 | 9.94 | 163.89 | – | 10.67 |
| `fact-byboth-empty` | 12288 | 12288 | 375.05 | 13.82 | 368.45 | – | 14.98 |
| `fact-bytwo-empty` | 12288 | 12288 | 256.10 | 9.32 | 237.50 | – | 9.00 |
| `fact-byboth-empty-b128` | 12288 | 12288 | 105.16 | 14.08 | 106.23 | – | 13.00 |
| `fact-bytext-empty-b128` | 12288 | 12288 | 70.09 | 10.75 | 71.26 | – | 12.22 |
| `fact-bytwo-empty-b128` | 12288 | 12288 | 78.21 | 2.66 | 73.88 | – | 3.33 |
| `fact-bycell-empty` | 12288 | 12288 | 51.68 | 5.36 | 51.27 | – | 5.35 |
| `fact-pair-empty` | 12288 | 512 | 230.34 | 28.26 | 233.95 | – | 23.24 |
| `fact-pair-empty` | 12288 | 12288 | 576.70 | 28.17 | 659.26 | – | 23.26 |
| `fact-pair-empty-b128` | 12288 | 512 | 233.36 | 27.39 | 262.93 | – | 25.88 |
| `fact-pair-empty-b128` | 12288 | 12288 | 239.71 | 27.61 | 230.84 | – | 25.44 |

## Change the data without changing the questions

With 8,192 numbers instead of empty cells, asking ISFORMULA inside
BYROW still cost 75.61 ms versus 33.16 ms in 128-row blocks. Smaller
mixed cases alternate literal row numbers with formulas such as
`=2+$A$1`. The kind and text checks must distinguish even rows from
odd ones. Live cases use formulas throughout. These times include
recalculating the source formulas.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fact-by-numbers` | 8192 | 8192 | 67.43 | 4.35 | 75.61 | – | 4.98 |
| `fact-byblank-numbers` | 8192 | 8192 | 27.87 | 4.41 | 29.00 | – | 4.21 |
| `fact-raw-numbers` | 8192 | 8192 | 16.16 | 3.27 | 19.36 | – | 4.29 |
| `fact-by-numbers-b128` | 8192 | 8192 | 40.55 | 2.38 | 33.16 | – | 2.31 |
| `fact-by-mixed` | 2048 | 2048 | 17.17 | 2.41 | 16.58 | – | 3.61 |
| `fact-bytext-mixed` | 2048 | 2048 | 26.18 | 5.17 | 28.33 | – | 4.22 |
| `fact-byboth-mixed` | 2048 | 2048 | 36.64 | 5.63 | 40.74 | – | 4.77 |
| `fact-bycell-mixed` | 2048 | 2048 | 15.03 | 2.26 | 15.76 | – | 2.88 |
| `fact-byboth-mixed-b128` | 2048 | 2048 | 33.23 | 5.84 | 31.19 | – | 5.00 |
| `fact-by-live` | 2048 | 2048 | 28.58 | 2.63 | 20.90 | – | 2.66 |
| `fact-bytext-live` | 2048 | 2048 | 39.97 | 5.08 | 59.28 | – | 4.89 |
| `fact-byblank-live` | 2048 | 2048 | 16.26 | 2.03 | 18.41 | – | 2.48 |
| `fact-bycell-live` | 2048 | 2048 | 19.93 | 1.89 | 20.05 | – | 2.15 |

## Shrink and restore the input spill

C1 spills a SEQUENCE starting at 1 + A1. The fixed case always
has 8,192 rows. The shrinking variant has 4,096 at A1 = 2.
ISFORMULA must be true only at C1, ISBLANK must detect the
vacated cells and the per-row sums must recover after restoration.
A 1,025-row variant also checks an incomplete final block.

| Method | Engine | Full (1) | Edit (2) | Restore (1) | Repeat (2) |
| --- | --- | ---: | ---: | ---: | ---: |
| by-spill | dna | 80.41 | 83.44 | 81.01 | 76.70 |
| by-spill | excel | 6.12 | 9.12 | 6.37 | 6.20 |
| by-shrink | dna | 74.36 | 76.53 | 76.09 | 73.26 |
| by-shrink | excel | 5.11 | 10.98 | 10.41 | 10.26 |
| byblank-shrink | dna | 46.06 | 46.26 | 42.62 | 44.02 |
| byblank-shrink | excel | 6.38 | 8.58 | 8.00 | 6.89 |
| bycell-shrink | dna | 53.69 | 51.31 | 53.09 | 52.33 |
| bycell-shrink | excel | 6.93 | 9.97 | 7.36 | 7.60 |

## Where to look

* [ISFORMULA](../../crates/calc-func/src/catalogue/information.rs#L210)
  distinguishes a range from a single cell. The [range path](../../crates/calc-fml/src/eval/cells.rs#L693)
  records one area and then checks the cells. A sequence of
  [single-cell calls](../../crates/calc-fml/src/eval/cells.rs#L670)
  records the formula status or text of each cell separately.
* [Recording a fact](../../crates/calc-engine/src/recalc.rs#L8953)
  tests membership in a vector before appending. N distinct facts
  in one evaluation would require N(N−1)/2 equality checks in that loop.
  With 32,768 facts that is about 537 million comparisons.
  For 256 separate evaluations of 128 facts it is about 2.08 million.
  These are counts predicted by the code for those inputs. Timers
  include other work and do not instrument that loop.


## Verification and reproduction

The 603 paired trials covered 201 batch settings and
195 distinct shape and size combinations. Four-worker replays added
45 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. DNA checked the saved values on reopening and after
recalculation. All five DNA publication counts matched the total of B and C formulas.
Excel also checked for a blank cell below the B results. IFNA checks the
fallback for missing formula text. No navigation
was timed.

* Windows checkout `e89f91945` used the optimized native perf build
  from `14a46e444`.
  The calculation engine, formula metadata and benchmark sources matched.
  Changes to structured table references, clipboard operations and UI
  were outside this workload.
  SHA-256 `7987AA23EEA294CE04AA3C76F1BEA4656ADC9B60D499A3383212C2E20DE5BB34`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 58.4 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for the initial batches and a second for the five follow-up sizes.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-FactBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -LineScan -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/fact-$Id"
}
Invoke-FactBatch grid '1024' '1024' 'fact-by-empty,fact-byblank-empty,fact-by-empty-b128,fact-raw-empty,fact-raw-empty-b128,fact-kind-empty,fact-kind-empty-b128,fact-value-empty' 1
Invoke-FactBatch small '4096' '4096' 'fact-by-empty,fact-byblank-empty,fact-by-empty-b128,fact-raw-empty,fact-raw-empty-b128,fact-kind-empty,fact-kind-empty-b128,fact-value-empty' 1
Invoke-FactBatch middle '8192' '8192' 'fact-by-empty,fact-byblank-empty,fact-by-empty-b128,fact-raw-empty,fact-raw-empty-b128,fact-kind-empty,fact-kind-empty-b128,fact-value-empty' 1
Invoke-FactBatch large '16384' '16384' 'fact-by-empty,fact-byblank-empty,fact-by-empty-b128,fact-raw-empty,fact-raw-empty-b128,fact-kind-empty,fact-kind-empty-b128,fact-value-empty' 1
Invoke-FactBatch sweep '8192' '4,256,2048,4096,16384' 'fact-kind-empty,fact-blank-empty,fact-text-empty,fact-kind-empty-b128,fact-row-empty' 1
Invoke-FactBatch combine '1024,4096,8192' '8192' 'fact-kind-empty,fact-text-empty,fact-twice-empty,fact-double-empty,fact-pair-empty,fact-pair-empty-b128,fact-turn-empty,fact-pulse-empty,fact-reverse-empty' 1
Invoke-FactBatch bypair '12288' '12288' 'fact-by-empty,fact-bytext-empty,fact-byboth-empty,fact-bytwo-empty,fact-byboth-empty-b128,fact-bytext-empty-b128,fact-bytwo-empty-b128,fact-bycell-empty' 1
Invoke-FactBatch numbered '8192' '8192' 'fact-kind-numbers,fact-by-numbers,fact-byblank-numbers,fact-bytext-numbers,fact-byboth-numbers,fact-raw-numbers,fact-by-numbers-b128,fact-text-numbers,fact-row-numbers,fact-type-numbers,fact-address-numbers' 1
Invoke-FactBatch mixed '2048' '2048' 'fact-kind-mixed,fact-text-mixed,fact-pair-mixed,fact-by-mixed,fact-bytext-mixed,fact-byboth-mixed,fact-byblank-mixed,fact-bycell-mixed,fact-raw-mixed,fact-byboth-mixed-b128,fact-value-mixed' 1
Invoke-FactBatch live '2048' '2048' 'fact-kind-live,fact-text-live,fact-raw-live,fact-by-live,fact-bytext-live,fact-byblank-live,fact-bycell-live,fact-value-live,fact-turn-live' 1
Invoke-FactBatch tail '513' '513' 'fact-kind-mixed-b128,fact-pair-mixed-b128,fact-byboth-mixed-b128,fact-raw-mixed-b128,fact-bycell-mixed-b128,fact-kind-mixed-rows,fact-text-mixed-rows,fact-value-mixed-rows' 1
Invoke-FactBatch packs '24576' '24576' 'fact-by-empty-b128,fact-by-empty-b512,fact-by-empty-b2048,fact-by-empty-b4096,fact-by-empty,fact-byblank-empty,fact-raw-empty' 1
Invoke-FactBatch ceiling '32768' '32768' 'fact-by-empty,fact-by-empty-b128,fact-raw-empty,fact-byblank-empty,fact-bycell-empty' 1
Invoke-FactBatch stable '16384' '2,4096,16384' 'fact-kind-empty,fact-kind-empty-b128,fact-blank-empty,fact-row-empty' 1
Invoke-FactBatch offset '12288' '512,12288' 'fact-kind-empty,fact-kind-empty-b128,fact-value-empty,fact-pair-empty,fact-pair-empty-b128' 1
Invoke-FactBatch spill '8192' '8192' 'fact-kind-spill,fact-by-spill,fact-byblank-spill,fact-bycell-spill,fact-raw-spill,fact-by-spill-b128,fact-value-spill,fact-blank-spill' 1
Invoke-FactBatch recover '8192' '8192' 'fact-kind-shrink,fact-by-shrink,fact-byblank-shrink,fact-bycell-shrink,fact-raw-shrink,fact-by-shrink-b128,fact-value-shrink,fact-blank-shrink' 1
Invoke-FactBatch odd '1025' '1025' 'fact-bycell-shrink-b128,fact-byblank-shrink-b128,fact-raw-shrink-b128,fact-kind-shrink-b128,fact-value-shrink' 1
Invoke-FactBatch near20480 '20480' '20480' 'fact-byblank-empty,fact-by-empty,fact-by-empty-b128' 1
Invoke-FactBatch near22528 '22528' '22528' 'fact-byblank-empty,fact-by-empty,fact-by-empty-b128' 1
Invoke-FactBatch near24576 '24576' '24576' 'fact-byblank-empty,fact-by-empty,fact-by-empty-b128' 1
Invoke-FactBatch near26624 '26624' '26624' 'fact-byblank-empty,fact-by-empty,fact-by-empty-b128' 1
Invoke-FactBatch near28672 '28672' '28672' 'fact-byblank-empty,fact-by-empty,fact-by-empty-b128' 1
Invoke-FactBatch middle4 '8192' '8192' 'fact-by-empty,fact-byblank-empty,fact-by-empty-b128,fact-raw-empty,fact-raw-empty-b128,fact-kind-empty,fact-kind-empty-b128,fact-value-empty' 4
Invoke-FactBatch packs4 '24576' '24576' 'fact-by-empty-b128,fact-by-empty,fact-byblank-empty,fact-raw-empty' 4
Invoke-FactBatch ceiling4 '32768' '32768' 'fact-by-empty,fact-by-empty-b128,fact-raw-empty' 4
```
