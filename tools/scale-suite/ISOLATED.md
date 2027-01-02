# Formula checks slow down with unrelated What-If tables

[Generator](isolated.ps1) · [Parameters](README.md#formula-checks-away-from-what-if-tables) · [All medians and ranges](isolated-3c1c35be0.csv)

**An empty sheet is enough.** Checking 131,072 blank cells on a second
sheet with ISFORMULA took 98.09 ms on a repeated edit in DNA. Replacing
512 ordinary formulas on the first sheet with What-If tables raised
that time to 267.94 ms. Excel took 7.20 and 6.68 ms respectively.
All the What-If results are on the first sheet. None is an input
to the formula under test.

```excel
=SEQUENCE(4)+(SUM(--ISFORMULA(Elsewhere!H1:H131072))-0)+$A$1
```

A1 changes from 1 to 2, back to 1 and again to 2. B1 spills four
values. Another 512 B formulas read the 512 results in E and add
4 and A1. The results in E have no dependency on A1. Every edit
published exactly 513 formulas in DNA in both layouts. Dispatch took
0.66 and 1.35 ms on the repeat. Most of the extra
time was spent after dispatch.

Times below are medians of three runs in milliseconds. Repeat is
the last edit. DNA used one worker unless marked (4). Compare
growth within each engine. Excel includes COM and its own automatic
calculation of What-If tables.

## Vary cells inspected and table count independently

Here H is blank on the same sheet. N counts H positions. M counts
single-result tables, or ordinary formulas at identical addresses in
the plain control. Difference subtracts the plain median from the
ISFORMULA median in DNA. ISBLANK and no read retain the tables and
all M separate result checks.

| H positions | Results | DNA audit | DNA plain | Difference | DNA ISBLANK | DNA no read | Excel audit | Excel ISBLANK | Excel no read |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4096 | 1 | 3.42 | 3.04 | 0.38 | 3.74 | 0.10 | 4.12 | 2.17 | 1.18 |
| 4096 | 64 | 4.74 | 3.54 | 1.20 | 4.41 | 0.56 | 1.86 | 1.68 | 2.61 |
| 4096 | 256 | 9.01 | 4.35 | 4.66 | 5.84 | 2.68 | 1.40 | 4.21 | 3.61 |
| 4096 | 512 | 13.73 | 7.03 | 6.70 | 7.52 | 4.49 | 2.09 | 2.82 | 2.89 |
| 32768 | 1 | 21.96 | 22.29 | -0.33 | 28.19 | 0.13 | 2.61 | 3.89 | 4.61 |
| 32768 | 64 | 27.66 | 22.83 | 4.83 | 30.48 | 0.85 | 2.99 | 4.30 | 3.55 |
| 32768 | 256 | 46.94 | 24.95 | 21.98 | 33.93 | 2.17 | 3.62 | 6.69 | 2.97 |
| 32768 | 512 | 72.93 | 25.50 | 47.42 | 34.43 | 4.70 | 4.34 | 6.99 | 2.73 |
| 131072 | 1 | 96.30 | 94.21 | 2.09 | 115.83 | 0.12 | 7.15 | 9.91 | 2.41 |
| 131072 | 64 | 122.52 | 96.88 | 25.64 | 116.49 | 0.68 | 5.70 | 11.14 | 2.56 |
| 131072 | 256 | 184.11 | 95.24 | 88.87 | 125.42 | 1.92 | 5.20 | 13.01 | 2.01 |
| 131072 | 512 | 271.46 | 100.04 | 171.42 | 123.50 | 4.16 | 7.91 | 10.93 | 4.54 |

With 512 tables the difference grows from 6.70 to
47.42 to 171.42 ms as N grows. Doubling
N again gives 362.45 ms.
The ISBLANK comparison shows why the size of H alone is insufficient
to explain the increase.

## Hold the 512 results fixed

Change only the first K results to tables (`kK`), leaving all header,
input, result and reader addresses fixed. Then distribute the 512
trials across T equally tall tables (`tT`). The latter changes header
count and spacing. Both experiments point to the number of separate
table definitions. The single tall table has all 512 substitutions.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `isolated-audit-empty-tables` | 131072 | 512 | 276.14 | 118.60 | 271.46 | 308.09 | 7.91 |
| `isolated-audit-empty-plain` | 131072 | 512 | 100.27 | 7.38 | 100.04 | 108.14 | 7.09 |
| `isolated-audit-empty-k1` | 131072 | 512 | 108.10 | 9.31 | 96.68 | – | 14.46 |
| `isolated-audit-empty-k8` | 131072 | 512 | 103.36 | 12.55 | 104.15 | – | 6.41 |
| `isolated-audit-empty-k32` | 131072 | 512 | 113.83 | 17.11 | 108.58 | – | 8.23 |
| `isolated-audit-empty-k128` | 131072 | 512 | 154.47 | 41.03 | 140.75 | – | 11.49 |
| `isolated-audit-empty-k256` | 131072 | 512 | 196.87 | 63.06 | 186.58 | – | 7.83 |
| `isolated-audit-empty-k384` | 131072 | 512 | 232.82 | 91.75 | 223.48 | – | 13.26 |
| `isolated-audit-empty-t1` | 131072 | 512 | 97.79 | 20.49 | 100.22 | – | 7.03 |
| `isolated-audit-empty-t8` | 131072 | 512 | 100.99 | 19.04 | 109.53 | – | 6.28 |
| `isolated-audit-empty-t32` | 131072 | 512 | 109.94 | 23.98 | 111.92 | – | 6.67 |
| `isolated-audit-empty-t128` | 131072 | 512 | 154.63 | 39.14 | 151.03 | – | 7.20 |
| `isolated-audit-empty-t256` | 131072 | 512 | 184.14 | 62.02 | 184.91 | – | 5.55 |
| `isolated-audit-empty-t512` | 131072 | 512 | 287.85 | 102.24 | 269.02 | – | 10.48 |

## Change the branch in the same workbook

At N = 131072, `pulse` reads ISFORMULA only at 1 and `reverse`
only at 2. `swap` reads ISFORMULA at 1 and ISBLANK at 2. The slow
phase follows the selected function in DNA, even when the other
branch reads every cell on the same empty second sheet. Switching
back recovers the earlier cost.

| Operation | M | DNA to 2 | DNA back to 1 | DNA to 2 again | Excel to 2 | Excel back to 1 | Excel to 2 again |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `isolated-pulse-empty-tables` | 1 | 0.52 | 95.79 | 0.32 | 1.74 | 5.60 | 1.17 |
| `isolated-pulse-empty-tables` | 512 | 4.77 | 277.90 | 4.00 | 2.24 | 6.57 | 1.38 |
| `isolated-reverse-empty-tables` | 1 | 99.74 | 0.21 | 94.11 | 9.15 | 1.57 | 6.54 |
| `isolated-reverse-empty-tables` | 512 | 281.41 | 4.11 | 265.61 | 7.17 | 1.42 | 6.63 |
| `isolated-swap-empty-tables` | 1 | 123.25 | 96.92 | 120.97 | 10.27 | 5.77 | 12.83 |
| `isolated-swap-empty-tables` | 512 | 125.31 | 272.97 | 119.31 | 11.11 | 5.16 | 9.91 |
| `isolated-swap-empty-plain` | 1 | 113.52 | 89.96 | 113.36 | 13.43 | 7.39 | 11.86 |
| `isolated-swap-empty-plain` | 512 | 127.18 | 103.80 | 124.64 | 12.22 | 5.94 | 9.37 |
| `isolated-swap-other-tables` | 1 | 118.67 | 94.25 | 116.86 | 11.46 | 6.27 | 8.91 |
| `isolated-swap-other-tables` | 512 | 123.54 | 267.90 | 118.80 | 10.76 | 4.86 | 9.27 |

## Move the read or change the question

`length` sums the lengths of FORMULATEXT strings, treating #N/A as
zero. It shows the same sensitivity on another sheet. SUM (`total`)
and ISBLANK (`vacant`) provide ordinary value checks. The largest
cases repeat the audit with four DNA workers as well.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `isolated-length-other-tables` | 131072 | 16 | 94.06 | 679.10 | 101.14 | – | 28.18 |
| `isolated-length-other-plain` | 131072 | 16 | 88.03 | 26.46 | 91.96 | – | 24.65 |
| `isolated-audit-other-tables` | 131072 | 512 | 268.85 | 119.54 | 267.94 | 288.10 | 6.68 |
| `isolated-audit-other-plain` | 131072 | 512 | 103.41 | 6.58 | 98.09 | 105.13 | 7.20 |
| `isolated-length-other-tables` | 131072 | 512 | 275.57 | 21616.73 | 271.99 | 280.48 | 21.97 |
| `isolated-length-other-plain` | 131072 | 512 | 95.92 | 25.39 | 95.24 | 98.51 | 24.08 |
| `isolated-vacant-other-tables` | 131072 | 512 | 142.56 | 111.04 | 124.94 | – | 10.84 |
| `isolated-total-other-tables` | 131072 | 512 | 11.55 | 104.25 | 4.40 | – | 1.74 |
| `isolated-audit-empty-tables` | 262144 | 512 | 552.93 | 125.37 | 551.74 | 4871.21 | 12.33 |
| `isolated-audit-empty-plain` | 262144 | 512 | 196.12 | 10.72 | 189.30 | 251.99 | 10.95 |
| `isolated-audit-empty-t1` | 262144 | 512 | 189.16 | 18.28 | 192.23 | 209.19 | 11.37 |
| `isolated-vacant-empty-tables` | 262144 | 512 | 256.33 | 122.33 | 236.89 | 243.65 | 19.78 |
| `isolated-length-empty-tables` | 262144 | 512 | 569.66 | 44667.85 | 563.50 | – | 49.33 |
| `isolated-audit-other-tables` | 262144 | 512 | 536.56 | 113.50 | 529.42 | 548.90 | 10.65 |
| `isolated-off-empty-tables` | 262144 | 512 | 12.14 | 105.88 | 3.75 | – | 1.55 |

The first four-worker batch (`high4`) was noisy. At 262,144
positions its three same-sheet audit repeats ranged from
550.41 to
4956.24 ms.
Even the following plain workbook showed unusually slow full
calculations. Repeating all five cases in reverse order (`confirm4`)
gave 181.89 and 536.41 ms for the plain
and many-table audit, and 187.04 and 519.19
ms for one tall table and the other-sheet audit. Both batches are in
the CSV. The multi-second spikes did not recur and are excluded from
the interpretation. The table displays the original four-worker batch.

**Excel shows a different cost on full calculation.** With the same
131,072 empty positions on the other sheet, increasing the table count
from 16 to 512 raised Excel's full FORMULATEXT calculation from
679.10
to 21616.73 ms.
The repeated edit took 28.18
and 21.97 ms.
At 512 tables ISFORMULA took 119.54 ms
on full calculation. The large increase is specific to the question
asked and the calculation phase. These measurements cannot establish
how Excel implements it. **Start small** when reproducing the `length`
batches in Excel. The largest case spent about
45 seconds
on one full calculation alone.

## Filled ranges, changing spills and individual answers

The excess also appears for numeric constants and an H spill whose
values change with A1. Only its anchor contains a formula. The spill
has its own calculation cost, so compare the same operation and data
with ordinary E formulas first. The CSV includes SUM and ISBLANK
for both sources, plus element-wise checks on both.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `isolated-audit-numbers-tables` | 32768 | 256 | 49.85 | 50.00 | 55.22 | – | 2.96 |
| `isolated-audit-numbers-plain` | 32768 | 256 | 25.58 | 3.38 | 27.79 | – | 2.38 |
| `isolated-length-numbers-tables` | 32768 | 256 | 49.75 | 3512.17 | 49.35 | – | 7.44 |
| `isolated-length-numbers-plain` | 32768 | 256 | 24.29 | 10.02 | 24.09 | – | 10.87 |
| `isolated-audit-spill-tables` | 32768 | 256 | 60.20 | 64.21 | 60.36 | – | 8.95 |
| `isolated-audit-spill-plain` | 32768 | 256 | 43.57 | 6.03 | 33.77 | – | 7.46 |
| `isolated-length-spill-tables` | 32768 | 256 | 65.17 | 3827.12 | 55.41 | – | 14.28 |
| `isolated-length-spill-plain` | 32768 | 256 | 35.94 | 12.04 | 34.19 | – | 13.07 |

The next checks return one answer per H position. `kind` and `text`
test formula presence and length, `blank` tests emptiness and `value`
uses the cells directly. The CSV also covers a bare sequence, SUM,
COUNT, BYROW with ISFORMULA and MAP with INDEX.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `isolated-kind-empty-tables` | 16384 | 512 | 87.28 | 108.14 | 70.95 | – | 6.92 |
| `isolated-kind-empty-plain` | 16384 | 512 | 47.22 | 6.40 | 46.96 | – | 8.09 |
| `isolated-blank-empty-tables` | 16384 | 512 | 59.10 | 102.33 | 48.75 | – | 7.70 |
| `isolated-value-empty-tables` | 16384 | 512 | 49.30 | 109.43 | 41.34 | – | 4.56 |
| `isolated-text-empty-tables` | 16384 | 512 | 92.14 | 6289.03 | 80.45 | – | 7.20 |
| `isolated-text-empty-plain` | 16384 | 512 | 51.76 | 9.04 | 57.64 | – | 8.30 |

## Why the product of the two sizes matters

The [range reader](../../crates/calc-fml/src/eval/cells.rs#L693)
records one area dependency and calls the host once per position.
Both [formula presence and text](../../crates/calc-engine/src/read.rs#L3369)
can fall through to [a linear search](../../crates/calc-doc-model/src/definitions.rs#L1410)
of the workbook's What-If tables. On blank H every position misses
every table, including tables on other sheets. That loop does work
proportional to N × T for a range pass. At 262,144 positions and
512 tables this implies 134,217,728 containment tests per pass.
This count follows from the source. We did not profile those calls
or infer the complexity of the whole recalculation.

The [earlier What-If tests](TRIALS.md) change model inputs. These
edits leave those inputs alone. The four-output audit uses one range
argument and avoids the [repeated callbacks](FACTS.md).


## Verification and reproduction

The 408 paired runs covered 136 distinct configurations.
Four-worker replays added 54 DNA runs. Regenerated workbook
parts matched. The generator writes macro-free workbooks and stores
zero for every What-If result. Every trial value is positive, so
reading a cached zero would fail the checks.

Both engines returned exactly the row number plus A1 throughout the
B results on full calculation and after each change. Excel checked
the blank immediately below. DNA checked saved values on reopening and
after recalculation. Publication counts matched the B formulas plus
the optional H anchor on edits, with M more results and one formula
per header on full calculations. These checks cover the observed
outputs, including all M trial values. A sum alone cannot detect
offsetting errors in individual H positions.

* Windows checkout `3c1c35be0` used the optimized native perf build
  from `14a46e444`. The engine, formula metadata and benchmark
  sources used here matched. Changes to structured references in Excel
  tables, the clipboard and UI were outside this workload.
  SHA-256 `7987AA23EEA294CE04AA3C76F1BEA4656ADC9B60D499A3383212C2E20DE5BB34`. A fresh process ran each DNA sample.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. The paired
  runs used identical files in three guarded private sessions. An
  earlier combined capture exceeded the session time limit. All of its
  timings were discarded and the batches rerun separately. Excel timings
  include COM calls. Open can include calculation and file access.
  A warm-up CalculateFull preceded the timed full calculation. Edits
  used automatic calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 54.5 MiB
  including checks and save. Excel memory and navigation were not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. The commands
start a separate guarded private Excel session per paired batch.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-IsolatedBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Trials -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/isolated-$Id"
}
Invoke-IsolatedBatch grid '4096,32768,131072' '1,64,256,512' 'isolated-audit-empty-tables,isolated-audit-empty-plain,isolated-vacant-empty-tables,isolated-off-empty-tables' 1
Invoke-IsolatedBatch split '131072' '512' 'isolated-audit-empty-t1,isolated-audit-empty-t8,isolated-audit-empty-t32,isolated-audit-empty-t128,isolated-audit-empty-t256,isolated-audit-empty-t512' 1
Invoke-IsolatedBatch mix '131072' '512' 'isolated-audit-empty-k1,isolated-audit-empty-k8,isolated-audit-empty-k32,isolated-audit-empty-k128,isolated-audit-empty-k256,isolated-audit-empty-k384' 1
Invoke-IsolatedBatch across '131072' '16,512' 'isolated-audit-other-tables,isolated-audit-other-plain,isolated-length-other-tables,isolated-length-other-plain,isolated-vacant-other-tables,isolated-total-other-tables' 1
Invoke-IsolatedBatch flip '131072' '1,512' 'isolated-pulse-empty-tables,isolated-reverse-empty-tables,isolated-swap-empty-tables,isolated-swap-empty-plain,isolated-swap-other-tables' 1
Invoke-IsolatedBatch high '262144' '512' 'isolated-audit-empty-tables,isolated-audit-empty-plain,isolated-audit-empty-t1,isolated-vacant-empty-tables,isolated-length-empty-tables,isolated-audit-other-tables,isolated-off-empty-tables' 1
Invoke-IsolatedBatch numbers '32768' '256' 'isolated-audit-numbers-tables,isolated-audit-numbers-plain,isolated-length-numbers-tables,isolated-length-numbers-plain,isolated-vacant-numbers-tables,isolated-total-numbers-tables' 1
Invoke-IsolatedBatch dynamic '32768' '256' 'isolated-audit-spill-tables,isolated-audit-spill-plain,isolated-length-spill-tables,isolated-length-spill-plain,isolated-vacant-spill-tables,isolated-total-spill-tables' 1
Invoke-IsolatedBatch array '16384' '4,512' 'isolated-kind-empty-tables,isolated-kind-empty-plain,isolated-blank-empty-tables,isolated-value-empty-tables,isolated-text-empty-tables,isolated-text-empty-plain,isolated-bare-empty-tables,isolated-sum-empty-tables,isolated-count-empty-tables' 1
Invoke-IsolatedBatch vector '16384' '256' 'isolated-kind-spill-tables,isolated-kind-spill-plain,isolated-blank-spill-tables,isolated-text-spill-tables,isolated-value-spill-tables,isolated-value-spill-plain,isolated-kind-numbers-tables,isolated-blank-numbers-tables,isolated-value-numbers-tables' 1
Invoke-IsolatedBatch callbacks '8192' '1,512' 'isolated-by-empty-tables,isolated-by-empty-plain,isolated-map-empty-tables,isolated-map-empty-plain' 1
Invoke-IsolatedBatch grid4 '131072' '512' 'isolated-audit-empty-tables,isolated-audit-empty-plain,isolated-vacant-empty-tables,isolated-off-empty-tables' 4
Invoke-IsolatedBatch across4 '131072' '512' 'isolated-audit-other-tables,isolated-audit-other-plain,isolated-length-other-tables,isolated-length-other-plain' 4
Invoke-IsolatedBatch high4 '262144' '512' 'isolated-audit-empty-tables,isolated-audit-empty-plain,isolated-audit-empty-t1,isolated-vacant-empty-tables,isolated-audit-other-tables' 4
Invoke-IsolatedBatch confirm4 '262144' '512' 'isolated-audit-other-tables,isolated-vacant-empty-tables,isolated-audit-empty-t1,isolated-audit-empty-plain,isolated-audit-empty-tables' 4
```
