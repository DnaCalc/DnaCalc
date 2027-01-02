# Repeated line fitting in forecast spills

[Generator](fit.ps1) · [Parameters](README.md#forecasts-over-shared-history) · [All measurements](fit-9babccb71.csv)

## Same history, many predictions

Changing A1 for 1,024 predictions over 512 historical pairs took
**708.65 ms** in DNA with FORECAST.LINEAR and **4.01 ms**
with explicit SLOPE and INTERCEPT (176.9× difference). Excel took
17.47 and 1.89 ms on the same files. Each workbook
has a single formula. Both give exactly the same spill in this test.

With 1,024 pairs, multiplying prediction count by 16 increased DNA
repeat edit time 15.3×. With 128 predictions, increasing
the history by 16 increased it 15.1×. Increasing both
by 16 cost 197.2× for FORECAST.LINEAR,
200.9× for legacy FORECAST
and 9.6× for explicit coefficients.
This is consistent with fitting all M pairs for each of N predictions.
The timings describe these sizes only. Excel also slowed with larger
arrays. At the largest grid point the edit took
5.62 ms in Excel against
1.52 ms for its explicit coefficients.
The small Excel timings include COM overhead and do not determine
its complexity class.

All tables show median milliseconds over three trials. N counts predictions,
M counts history rows. Repeat is the last A1 edit in 1 → 2 → 1 → 2.
Published counts DNA formula anchors for that edit. Numbers in parentheses
give DNA worker counts. Excel reported 16 threads. A dash means no replay.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `linear-vector` | 8 | 64 | 1 | 0.91 | 1.13 | 0.83 | – | 0.94 |
| `split-vector` | 8 | 64 | 1 | 0.40 | 0.99 | 0.34 | – | 1.43 |
| `linear-vector` | 8 | 1024 | 1 | 10.67 | 1.20 | 10.73 | – | 1.78 |
| `split-vector` | 8 | 1024 | 1 | 2.72 | 1.41 | 2.75 | – | 1.28 |
| `linear-vector` | 32 | 1024 | 1 | 43.40 | 2.71 | 41.59 | – | 2.51 |
| `split-vector` | 32 | 1024 | 1 | 2.78 | 1.08 | 2.91 | – | 1.28 |
| `linear-vector` | 128 | 64 | 1 | 10.70 | 1.34 | 10.89 | – | 1.78 |
| `split-vector` | 128 | 64 | 1 | 0.68 | 1.12 | 0.59 | – | 1.39 |
| `linear-vector` | 128 | 256 | 1 | 41.97 | 2.15 | 40.14 | – | 2.13 |
| `split-vector` | 128 | 256 | 1 | 1.06 | 1.00 | 1.16 | – | 1.54 |
| `linear-vector` | 128 | 1024 | 1 | 177.65 | 5.99 | 164.50 | 165.90 | 5.62 |
| `forecast-vector` | 128 | 1024 | 1 | 164.47 | 6.01 | 161.39 | 174.18 | 4.97 |
| `split-vector` | 128 | 1024 | 1 | 2.95 | 0.98 | 3.30 | 2.84 | 1.52 |
| `linear-once` | 128 | 1024 | 1 | 1.85 | 0.98 | 1.77 | 2.02 | 1.08 |
| `linear-vector` | 128 | 4096 | 1 | 675.52 | 20.07 | 714.54 | 692.00 | 16.07 |
| `split-vector` | 128 | 4096 | 1 | 10.84 | 2.85 | 10.67 | 9.99 | 2.97 |
| `linear-once` | 128 | 4096 | 1 | 5.64 | 1.73 | 5.76 | – | 1.73 |
| `linear-cells` | 128 | 4096 | 128 | 658.07 | 5.41 | 799.89 | 718.95 | 5.98 |
| `linear-repeat` | 128 | 4096 | 1 | 651.25 | 17.49 | 689.12 | – | 20.39 |
| `linear-vector` | 1024 | 512 | 1 | 637.41 | 20.11 | 708.65 | – | 17.47 |
| `split-vector` | 1024 | 512 | 1 | 4.95 | 1.36 | 4.01 | – | 1.89 |
| `linear-once` | 1024 | 512 | 1 | 1.94 | 1.02 | 2.04 | – | 1.44 |
| `linear-cells` | 1024 | 512 | 1024 | 656.11 | 4.18 | 709.53 | – | 5.78 |
| `linear-repeat` | 1024 | 512 | 1 | 681.96 | 20.40 | 667.55 | – | 19.05 |

The two largest layouts both have 524,288 prediction–pair combinations.
Swapping 128 × 4,096 for 1,024 × 512 barely changed the vector edit.
Four DNA workers also left the 128 × 4,096 edit close to its single
worker time. With separate cells, Excel ran the edit faster than with
a spill at both layouts. Thread settings differ across engines.

## What makes the work repeat

The x values are evenly spaced around zero and y = 2x + 4. In Excel
notation the two main B1 formulas in the `deep` batch are

```excel
=(FORECAST.LINEAR(SEQUENCE(128)+$A$1,$D$1:$D$4096,$C$1:$C$4096)-4)/2
=(SLOPE($D$1:$D$4096,$C$1:$C$4096)*(SEQUENCE(128)+$A$1)+INTERCEPT($D$1:$D$4096,$C$1:$C$4096)-4)/2
```

* Supplying the **same** x query 128 times still cost 689.12 ms.
  Supplying it once and adding the same sequence afterwards took
  5.76 ms. Different query values are unnecessary for the slowdown.
* Moving A1 from the queries into the known y values (`shift`) kept
  the gap. `array` adds zero to known y without changing the data.
* Putting SLOPE and INTERCEPT inside MAP took
  299.10 ms. Binding the two numbers with LET
  outside the same MAP took 3.04 ms.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `linear-cells` | 128 | 1024 | 128 | 175.80 | 2.16 | 170.02 | 169.35 | 2.32 |
| `linear-map` | 128 | 1024 | 1 | 178.04 | 10.01 | 172.74 | 161.65 | 8.25 |
| `split-map` | 128 | 1024 | 1 | 304.97 | 17.99 | 299.10 | 326.47 | 17.71 |
| `split-cached` | 128 | 1024 | 1 | 2.90 | 1.26 | 3.04 | 3.86 | 1.31 |
| `linear-repeat` | 128 | 1024 | 1 | 165.39 | 4.71 | 165.56 | 165.78 | 5.80 |
| `linear-array` | 128 | 1024 | 1 | 165.45 | 5.01 | 163.94 | – | 6.58 |
| `linear-shift` | 128 | 1024 | 1 | 167.70 | 6.02 | 176.17 | – | 7.97 |
| `split-shift` | 128 | 1024 | 1 | 4.01 | 1.51 | 4.02 | – | 1.16 |

## Populated pairs and errors

Using only two distinct x values in 4,096 populated rows still took
768.26 ms. Leaving only the two endpoints populated took
1.45 ms at the same range length.
Both still describe the same line.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `linear-vector-two` | 128 | 64 | 1 | 11.77 | 1.44 | 11.51 | – | 1.46 |
| `linear-vector-sparse` | 128 | 64 | 1 | 1.22 | 1.38 | 1.22 | – | 1.39 |
| `linear-vector-two` | 128 | 4096 | 1 | 700.10 | 17.06 | 768.26 | – | 18.16 |
| `linear-vector-sparse` | 128 | 4096 | 1 | 1.19 | 7.73 | 1.45 | – | 8.30 |
| `split-vector-sparse` | 128 | 4096 | 1 | 0.59 | 1.67 | 0.53 | – | 1.85 |
| `linear-once-sparse` | 128 | 4096 | 1 | 0.27 | 1.55 | 0.25 | – | 2.87 |

The error cases check the precise error type before producing the
sequence. The unequal-length case (`short`) is cheap. A zero-variance
history (`flat`) also fails for every prediction but still costs
543.81 ms versus 5.48 ms
when evaluated once.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `linear-vector-short` | 128 | 4096 | 1 | 0.60 | 2.64 | 0.56 | 0.74 | 2.27 |
| `linear-vector-flat` | 128 | 4096 | 1 | 633.08 | 19.50 | 543.81 | 552.31 | 20.69 |
| `linear-once-flat` | 128 | 4096 | 1 | 5.55 | 1.70 | 5.48 | – | 2.94 |
| `linear-vector-first` | 128 | 64 | 1 | 1.78 | 1.31 | 1.59 | – | 1.13 |
| `linear-once-first` | 128 | 64 | 1 | 0.42 | 1.25 | 0.36 | – | 1.70 |
| `linear-vector-first` | 128 | 1024 | 1 | 18.72 | 1.17 | 19.90 | – | 1.54 |
| `linear-vector-last` | 128 | 1024 | 1 | 20.49 | 2.33 | 23.07 | – | 2.63 |
| `linear-once-first` | 128 | 1024 | 1 | 0.53 | 2.21 | 0.53 | – | 2.66 |
| `linear-once-last` | 128 | 1024 | 1 | 0.67 | 0.97 | 0.71 | – | 1.31 |

## When the very first pair is already an error

On the **same history with #DIV/0! in D1**, changing just the function
name from FORECAST.LINEAR to FORECAST took the DNA repeat edit from
100.76 to 1.53 ms.
Excel took 2.22 and 1.47 ms.
With an error at the end, DNA took
109.23 and 100.95 ms respectively.

The position matters for legacy FORECAST. `first`, `pK` and `last`
place the error in known y (the first history argument). Prefixing
the position with x moves it to known x. With the first x in error
the legacy function still pays for reading y. The `legacy` and
`positions` batches repeat some `invalid` and `reject` controls in
a second capture. For example the modern function took
82.83 ms with the first y in error on the first run.
Both captures showed a substantial cost even with that error in D1.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `forecast-vector-first` | 128 | 4096 | 1 | 1.49 | 1.24 | 1.53 | 1.52 | 1.47 |
| `forecast-vector-p2` | 128 | 4096 | 1 | 1.82 | 1.18 | 1.84 | – | 1.34 |
| `forecast-vector-p16` | 128 | 4096 | 1 | 1.98 | 2.82 | 2.03 | – | 1.25 |
| `forecast-vector-p128` | 128 | 4096 | 1 | 3.54 | 1.42 | 3.60 | – | 1.47 |
| `forecast-vector-p1024` | 128 | 4096 | 1 | 20.97 | 2.40 | 22.96 | – | 2.41 |
| `forecast-vector-p2048` | 128 | 4096 | 1 | 57.49 | 3.71 | 49.24 | 45.74 | 3.67 |
| `forecast-vector-last` | 128 | 4096 | 1 | 124.53 | 6.70 | 100.95 | 89.51 | 6.28 |
| `forecast-vector-xfirst` | 128 | 4096 | 1 | 45.36 | 1.27 | 43.41 | 40.41 | 1.48 |
| `forecast-vector-xp2048` | 128 | 4096 | 1 | 80.10 | 3.98 | 94.49 | – | 4.18 |
| `forecast-vector-xlast` | 128 | 4096 | 1 | 116.07 | 6.08 | 123.08 | – | 6.63 |
| `linear-vector-first` | 128 | 4096 | 1 | 90.78 | 1.24 | 100.76 | 88.34 | 2.22 |
| `linear-vector-p2048` | 128 | 4096 | 1 | 88.29 | 4.11 | 113.61 | – | 3.65 |
| `linear-vector-last` | 128 | 4096 | 1 | 98.34 | 6.15 | 109.23 | – | 6.38 |
| `linear-vector-xfirst` | 128 | 4096 | 1 | 101.20 | 1.29 | 94.27 | – | 1.13 |

## Source pointers

* [Both forecast entries](../../crates/calc-func/src/catalogue/statistics.rs#L582)
  obtain a scalar x, gather statistical pairs and call the same
  [prediction routine](../../crates/calc-func/src/ported/paired_stats_common.rs#L135).
  That routine calls [line_from_pairs](../../crates/calc-func/src/ported/paired_stats_common.rs#L120)
  for the slope and intercept. The observed growth fits repeated calls
  over a shared history. We did not count calls.
* [The catalogue](../../crates/calc-catalogue/src/ported.rs#L314)
  sets `reads_in_pairs` for FORECAST alone among these two functions.
  [Pair collection](../../crates/calc-func/src/catalogue/kit.rs#L971)
  checks the lengths first. With that flag it lets an error in y stop
  [the first read](../../crates/calc-func/src/catalogue/kit.rs#L815)
  and limit the second read to the same prefix. Without it both
  histories can be collected before processing the error.
  The tests use a single error. They do not establish interchangeability
  of the two functions on other error histories.

## Verification and reproduction

The 561 paired trials covered 187 batch settings and
176 distinct shape and size combinations. Four-worker replays added
66 DNA trials. All regenerated fixture hashes matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. Excel checked the cell after the
results was blank. DNA checked the saved values on reopening and after
recalculation. First and full publication counts matched the formula
anchor counts. No navigation was timed.

* Windows checkout `9babccb71` used the optimized native perf build
  from `468eeaaf3`.
  Engine and harness sources matched.
  SHA-256 `6D6D116D4FB933F08729B0A9DAB00666C60AA57242E7AB0EB27AFB531158824B`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 7.6 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used two guarded private sessions, the second for the legacy comparison.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-FitBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Fit -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/fit-$Id"
}
Invoke-FitBatch grid '8,32,128' '64,256,1024' 'linear-vector,forecast-vector,split-vector,linear-once' 1
Invoke-FitBatch plan '8,128' '64,1024' 'linear-cells,linear-map,split-map,split-cached,linear-repeat,linear-array,linear-shift,split-shift' 1
Invoke-FitBatch density '8,128' '64,1024,4096' 'linear-vector-two,linear-vector-sparse,split-vector-sparse,linear-once-sparse' 1
Invoke-FitBatch deep '128' '4096' 'linear-vector,split-vector,linear-once,linear-cells,linear-repeat' 1
Invoke-FitBatch long '1024' '512' 'linear-vector,split-vector,linear-once,linear-cells,linear-repeat' 1
Invoke-FitBatch invalid '8,128' '64,1024' 'linear-vector-first,linear-vector-last,linear-vector-xfirst,linear-vector-xlast,linear-vector-short,linear-vector-flat,linear-once-flat,linear-once-first,linear-once-last' 1
Invoke-FitBatch reject '128' '4096' 'linear-vector-short,linear-vector-first,linear-vector-xfirst,linear-vector-last,linear-vector-xlast,linear-vector-flat,linear-once-flat' 1
Invoke-FitBatch legacy '8,128' '64,1024' 'forecast-vector-first,forecast-vector-xfirst,forecast-vector-last,forecast-vector-xlast,forecast-vector-short,linear-vector-first,linear-vector-xfirst' 1
Invoke-FitBatch positions '128' '4096' 'forecast-vector-first,forecast-vector-p2,forecast-vector-p16,forecast-vector-p128,forecast-vector-p1024,forecast-vector-p2048,forecast-vector-last,forecast-vector-xfirst,forecast-vector-xp2048,forecast-vector-xlast,linear-vector-first,linear-vector-p2048,linear-vector-last,linear-vector-xfirst' 1
Invoke-FitBatch grid4 '128' '1024' 'linear-vector,forecast-vector,split-vector,linear-once' 4
Invoke-FitBatch plan4 '128' '1024' 'linear-cells,linear-map,split-map,split-cached,linear-repeat' 4
Invoke-FitBatch deep4 '128' '4096' 'linear-vector,split-vector,linear-cells' 4
Invoke-FitBatch reject4 '128' '4096' 'linear-vector-short,linear-vector-first,linear-vector-xfirst,linear-vector-last,linear-vector-flat' 4
Invoke-FitBatch positions4 '128' '4096' 'forecast-vector-first,forecast-vector-p2048,forecast-vector-last,forecast-vector-xfirst,linear-vector-first' 4
```
