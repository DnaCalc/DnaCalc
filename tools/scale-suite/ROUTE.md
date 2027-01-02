# When a longer calculation chain is faster

One changed reference **doubled the longest chain** from 256 to 512
formulas and **reduced the repeated edit from 110.97
to 35.49 ms** with four requested DNA workers.
The three samples spanned 87.51–119.66 and
35.46–37.58 ms respectively. With one worker the medians
were 41.29 and 36.00 ms. Excel took
8.52 and 5.19 ms. Every answer was identical.

[Generator](route.ps1) · [Shape parameters](README.md#scheduling-many-short-formulas) ·
[All medians and ranges](route-2784ea83e.csv)

## Reproduce the change

With A1 = 1, set B2 through B65 to A1 plus the row number. In B66
enter `=B2-2+66`, adjusting the two row numbers as you fill down
through B16385. These are 64 independent chains. The test uses
literal row numbers throughout. B1 contains `=$A$1+D1-1` and D1 contains `=1+1`.

In B65 replace `=$A$1+65` with `=B16322-16322+65`. This joins the
last chain to the tail of the first. The number of formulas and
the number of changed results stay fixed. Most dependency levels
now contain 63 or just one formula instead of 64.

N is the number of links per original chain and M is the number of
chains. A cold marker has the constant formula in D1. A live marker
reads A1 directly and B1 checks its result.

Times are medians of three runs in milliseconds. Repeat is the last
A1 change in 1 → 2 → 1 → 2. Parentheses give the requested worker
count. A dash means no replay. Add `route-` to the table names.

| Case | N | M | DNA full (4) | DNA repeat (1) | DNA repeat (2) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `plain-line-cold` | 256 | 64 | 103.20 | 41.29 | 71.58 | 110.97 | 8.52 |
| `plain-line-cold-delay256` | 256 | 64 | 35.35 | 36.00 | 36.77 | 35.49 | 5.19 |
| `plain-line-cold-up` | 256 | 64 | 97.87 | 41.73 | 54.12 | 96.71 | 14.29 |
| `plain-line-cold-up-delay256` | 256 | 64 | 37.21 | 47.60 | 40.74 | 36.44 | 9.97 |
| `plain-line-cold-delay64` | 64 | 63 | 8.63 | 9.15 | 9.13 | 8.67 | 2.13 |
| `plain-line-cold-delay64` | 64 | 64 | 9.70 | 10.03 | 9.57 | 10.85 | 1.98 |
| `plain-line-cold-delay64` | 64 | 65 | 23.18 | 9.60 | 12.75 | 23.53 | 1.97 |
| `plain-line-cold` | 64 | 63 | 10.93 | 8.79 | 8.68 | 10.05 | 1.94 |
| `plain-line-cold` | 64 | 64 | 26.28 | 8.46 | 14.44 | 26.21 | 2.38 |
| `plain-line-cold` | 64 | 65 | 23.60 | 8.64 | 13.86 | 27.01 | 2.41 |

The effect also occurs when the chains run upwards. At 65 chains
the change leaves 64 in parallel, so the saving largely disappears.

## The cost follows the number of wide levels

The [default thresholds](../../crates/calc-engine/src/state.rs#L616)
are 1,024 formulas in the calculation order and 64 in a level.
[Parallel evaluation](../../crates/calc-engine/src/recalc.rs#L3274)
also requires more than one worker. Each
[qualifying level](../../crates/calc-engine/src/recalc.rs#L3514)
[spawns workers](../../crates/calc-engine/src/recalc.rs#L3654)
in a separate scope. With four requested workers that is three
additional thread starts per qualifying level, even when the level
contains only two [32-formula chunks](../../crates/calc-engine/src/recalc.rs#L3272).
These counts follow from the source. The test measures elapsed time,
without tracing threads.

A growing number of levels therefore incurs repeated thread startup
and joining. The results show a step in cost at fixed depth and extra
work per wide level. They do not establish quadratic growth.

| Case | N | M | DNA full (4) | DNA repeat (1) | DNA repeat (2) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `plain-line-cold` | 16 | 63 | 3.88 | 2.16 | – | 4.39 | 1.16 |
| `plain-line-cold` | 16 | 64 | 11.36 | 2.23 | – | 11.10 | 1.62 |
| `plain-line-cold` | 64 | 63 | 12.61 | 9.03 | – | 11.99 | 2.17 |
| `plain-line-cold` | 64 | 64 | 41.07 | 11.32 | – | 59.52 | 2.02 |
| `plain-line-cold` | 192 | 63 | 36.25 | 27.71 | – | 32.54 | 3.68 |
| `plain-line-cold` | 192 | 64 | 116.54 | 26.48 | – | 124.92 | 3.80 |
| `plain-line-cold-delay1` | 64 | 64 | 25.16 | 8.65 | – | 26.45 | 3.11 |
| `plain-line-cold-delay16` | 64 | 64 | 21.98 | 8.84 | – | 21.24 | 1.74 |
| `plain-line-cold-delay32` | 64 | 64 | 22.09 | 8.72 | – | 17.05 | 7.32 |
| `plain-line-cold-delay48` | 64 | 64 | 16.63 | 8.66 | – | 15.40 | 2.26 |
| `plain-line-cold-delay63` | 64 | 64 | 10.83 | 9.85 | – | 10.47 | 2.77 |

In the last five rows only the target of B65 changes. Delay D means
that chain 64 starts after link D of chain 1. The number of levels
shared by all 64 chains decreases from 63 to 1.

## Full and incremental calculation can cross different thresholds

With 14 × 73 or 7 × 146 graph cells there are 1,024 formulas including
B1 and D1. The cold D1 does not depend on A1, so only 1,023 publish
on an edit. The live version reads A1 and all 1,024 publish. This
changes eligibility without changing the graph of chains.

| Case | N | M | DNA full (4) | DNA repeat (1) | DNA repeat (2) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `plain-line-cold` | 14 | 72 | 2.24 | 2.33 | – | 2.03 | 1.18 |
| `plain-line-cold` | 14 | 73 | 6.02 | 2.53 | – | 2.24 | 1.34 |
| `plain-line-cold` | 14 | 74 | 5.52 | 2.79 | – | 4.99 | 1.31 |
| `plain-line-live` | 14 | 72 | 2.33 | 2.48 | – | 2.45 | 1.34 |
| `plain-line-live` | 14 | 73 | 6.48 | 2.55 | – | 5.75 | 1.12 |
| `plain-line-live` | 14 | 74 | 5.93 | 2.70 | – | 5.92 | 1.77 |
| `plain-line-cold` | 7 | 146 | 4.61 | 2.11 | 2.11 | 2.52 | 1.55 |
| `plain-line-live` | 7 | 146 | 3.97 | 2.15 | 3.17 | 3.37 | 1.69 |

## An independent array can split the levels

Store complete chains one after the other. Put a separate formula in D
beside the end of chain 32. All 64 chains still depend only on A1.
Only B1 reads the marker. In full calculation a dynamic array can
[divide the order into stretches](../../crates/calc-engine/src/recalc.rs#L3437)
whose levels are processed separately. The cold marker is absent
from the edit order. The live marker remains in it.

| Case | N | M | DNA full (4) | DNA repeat (1) | DNA repeat (2) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `plain-block32-cold` | 64 | 64 | 23.31 | 8.19 | – | 22.36 | 2.35 |
| `array-block32-cold` | 64 | 64 | 9.71 | 9.96 | – | 24.89 | 2.37 |
| `cse-block32-cold` | 64 | 64 | 23.05 | 9.94 | – | 24.16 | 2.97 |
| `plain-block32-live` | 64 | 64 | 24.88 | 8.66 | – | 22.88 | 2.62 |
| `array-block32-live` | 64 | 64 | 10.91 | 9.25 | – | 10.61 | 2.74 |
| `cse-block32-live` | 64 | 64 | 23.29 | 9.28 | – | 24.37 | 2.65 |
| `array-block32-live-far` | 128 | 64 | 20.00 | 19.67 | – | 21.53 | 3.86 |
| `array-block32-cold-far` | 128 | 64 | 20.39 | 23.74 | – | 49.84 | 3.52 |
| `plain-block32-live-far` | 128 | 64 | 44.33 | 17.69 | – | 43.76 | 3.99 |
| `array-block32-live` | 128 | 64 | 19.00 | 19.98 | – | 21.19 | 4.14 |

With the dynamic array beside chain 32 the cold case took
24.89 ms on the repeat edit,
versus 10.61 ms when the marker
also changed. This reversal did not occur with the one-cell legacy
array. Moving the dynamic marker out to ZZ retained the effect.

A second sweep moves the marker one chain at a time. With 126 chains a 63/63 split puts both halves below 64.
At 127 chains at least one half reaches 64.

| Case | N | M | DNA full (4) | DNA repeat (1) | DNA repeat (2) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `array-block1-live` | 32 | 65 | 12.93 | 4.84 | – | 12.85 | 1.61 |
| `array-block2-live` | 32 | 65 | 5.54 | 4.66 | – | 6.07 | 2.19 |
| `array-block62-live` | 32 | 126 | 16.88 | 10.17 | – | 17.83 | 2.36 |
| `array-block63-live` | 32 | 126 | 9.60 | 10.54 | – | 10.62 | 2.82 |
| `array-block64-live` | 32 | 126 | 16.99 | 9.52 | – | 17.56 | 3.37 |
| `plain-block63-live` | 32 | 126 | 14.97 | 8.97 | – | 14.59 | 2.74 |
| `array-block62-live` | 32 | 127 | 16.72 | 10.00 | – | 18.72 | 2.47 |
| `array-block63-live` | 32 | 127 | 17.88 | 10.21 | – | 18.25 | 2.14 |
| `array-block64-live` | 32 | 127 | 17.93 | 10.92 | – | 18.02 | 2.68 |
| `plain-block63-live` | 32 | 127 | 14.31 | 9.51 | – | 13.33 | 2.34 |
| `array-block63-live` | 32 | 128 | 16.63 | 10.66 | – | 17.93 | 2.69 |
| `array-block64-live` | 32 | 128 | 23.66 | 9.67 | – | 25.06 | 2.66 |

At 65 chains moving from a 1/64 split to 2/63 avoids one wide
group per level. At 128 chains a 64/64 split creates two wide
groups per level, while 63/65 creates one.

## How much work is in a formula?

Fan uses only the first member of the prior group. Mesh averages
K row-adjusted values from that group. Flat has no chain dependencies.

| Case | N | M | DNA full (4) | DNA repeat (1) | DNA repeat (2) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `plain-flat-cold` | 64 | 63 | 7.34 | 9.14 | – | 7.00 | 1.60 |
| `plain-fan-cold` | 64 | 63 | 9.30 | 9.22 | – | 10.09 | 2.06 |
| `plain-mesh8-cold` | 64 | 63 | 23.71 | 19.53 | – | 21.93 | 9.84 |
| `plain-flat-cold` | 64 | 64 | 6.86 | 11.44 | – | 7.82 | 1.39 |
| `plain-fan-cold` | 64 | 64 | 29.88 | 8.90 | – | 29.26 | 1.94 |
| `plain-mesh8-cold` | 64 | 64 | 28.75 | 19.34 | – | 27.17 | 8.62 |
| `plain-mesh16-cold` | 32 | 63 | 19.30 | 15.15 | – | 17.09 | 3.07 |
| `plain-mesh16-cold` | 32 | 64 | 17.21 | 15.66 | – | 16.65 | 3.11 |
| `plain-mesh32-cold` | 32 | 63 | 29.64 | 27.68 | – | 31.69 | 2.88 |
| `plain-mesh32-cold` | 32 | 64 | 25.33 | 31.18 | – | 23.02 | 2.85 |

The direction changes as the arithmetic grows. Going from 63 to
64 chains made fan slower on four workers, but the 32-input mesh
became faster. Flat has only one broad group of independent formulas.

## A separate effect before evaluation

Here M = 32 and DNA uses one worker. The
[edit cache](../../crates/calc-engine/src/recalc.rs#L5561)
declines to keep a route when the workbook contains an array definition.
A dynamic array can change its extent. These controls keep the marker
at one cell and leave it untouched by the edit. Dispatch is included
in the total. Its timing covers other work as well.

| Shape | N | Full | First edit dispatch | Repeat dispatch | Repeat total | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `plain-line-cold` | 64 | 4.80 | 0.90 | 0.31 | 4.47 | 1.57 |
| `array-line-cold` | 64 | 5.35 | 0.90 | 0.69 | 5.67 | 1.56 |
| `plain-line-cold` | 256 | 17.41 | 2.55 | 0.94 | 18.59 | 2.97 |
| `array-line-cold` | 256 | 19.10 | 2.73 | 2.42 | 21.61 | 2.90 |
| `cse-line-cold` | 256 | 17.78 | 2.54 | 2.38 | 21.60 | 2.67 |
| `plain-flat-cold` | 256 | 16.56 | 3.36 | 2.84 | 19.60 | 1.83 |
| `array-flat-cold` | 256 | 17.66 | 4.08 | 4.01 | 24.81 | 1.84 |
| `plain-mesh8-cold` | 256 | 42.77 | 2.73 | 0.81 | 40.98 | 12.61 |
| `array-mesh8-cold` | 256 | 42.92 | 2.86 | 2.78 | 45.82 | 10.99 |
| `plain-line-cold-far` | 256 | 18.66 | 3.61 | 1.25 | 27.26 | 3.50 |
| `array-line-cold-far` | 256 | 18.37 | 2.78 | 2.51 | 24.73 | 2.84 |

At N = 256 with eight inputs per formula the repeat dispatch alone
took 0.81 ms with the
ordinary marker and 2.78 ms
with the dynamic marker. That difference is a small share of total
time here.

## Verification and reproduction

The 399 paired trials covered 133 batch settings and
127 distinct shape and size combinations. Two- and four-worker replays added
369 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. DNA checked the saved values on reopening and after
recalculation. DNA published N × M + 2 formulas on first and full calculation. Each edit published one fewer for cold markers and all formulas for live markers. Excel also checked the next B cell was blank. No navigation was timed.

* Windows checkout `2784ea83e` used the optimized native perf build
  from `02175f352`.
  The scheduler, calculation engine and benchmark sources matched. These arithmetic formulas use no function calls or tables, so changes to blank argument handling and structured references were outside this workload, as were desktop, add-in and host automation changes.
  SHA-256 `83C8533657DBD8A441695B1CFA3CA30FC2BBC0EBC9986437D499EB8F508B1A48`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 94.4 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-RouteBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -LevelGrid -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/route-$Id"
}
Invoke-RouteBatch grid '16,64,192' '62,63,64,65' 'route-plain-line-cold' 1
Invoke-RouteBatch width '64' '32,60,66,80,95,96,97,127,128,129,192,256' 'route-plain-line-cold' 1
Invoke-RouteBatch delay '64' '63,64,65' 'route-plain-line-cold-delay64,route-plain-line-cold' 1
Invoke-RouteBatch slide '64' '64' 'route-plain-line-cold-delay1,route-plain-line-cold-delay16,route-plain-line-cold-delay32,route-plain-line-cold-delay48,route-plain-line-cold-delay63' 1
Invoke-RouteBatch long '256' '64' 'route-plain-line-cold,route-plain-line-cold-delay256,route-plain-line-cold-up,route-plain-line-cold-up-delay256' 1
Invoke-RouteBatch edge '14' '72,73,74' 'route-plain-line-cold,route-plain-line-live' 1
Invoke-RouteBatch wave '7' '145,146,147' 'route-plain-line-cold,route-plain-line-live' 1
Invoke-RouteBatch shapes '64' '63,64' 'route-plain-flat-cold,route-plain-fan-cold,route-plain-line-cold-up,route-plain-mesh2-cold,route-plain-mesh8-cold' 1
Invoke-RouteBatch work '32' '63,64' 'route-plain-mesh16-cold,route-plain-mesh32-cold' 1
Invoke-RouteBatch marker '64' '63,64' 'route-plain-line-cold,route-array-line-cold,route-cse-line-cold,route-array-line-live,route-plain-line-live,route-cse-line-live' 1
Invoke-RouteBatch policy '16,64,256' '32' 'route-plain-line-cold,route-array-line-cold,route-cse-line-cold,route-plain-flat-cold,route-array-flat-cold,route-plain-mesh8-cold,route-array-mesh8-cold' 1
Invoke-RouteBatch far '256' '32' 'route-plain-line-cold-far,route-array-line-cold-far,route-cse-line-cold-far,route-plain-mesh8-cold-far,route-array-mesh8-cold-far' 1
Invoke-RouteBatch block '64' '64' 'route-plain-block32-cold,route-array-block32-cold,route-cse-block32-cold,route-plain-block32-live,route-array-block32-live,route-cse-block32-live' 1
Invoke-RouteBatch split '32' '64,65' 'route-array-block1-live,route-array-block2-live,route-array-block32-live,route-array-block63-live' 1
Invoke-RouteBatch half '32' '126,127,128' 'route-array-block62-live,route-array-block63-live,route-array-block64-live,route-plain-block63-live' 1
Invoke-RouteBatch place '128' '64' 'route-array-block32-live-far,route-array-block32-cold-far,route-plain-block32-live-far,route-array-block32-live' 1
Invoke-RouteBatch grid4 '16,64,192' '62,63,64,65' 'route-plain-line-cold' 4
Invoke-RouteBatch width4 '64' '32,60,66,80,95,96,97,127,128,129,192,256' 'route-plain-line-cold' 4
Invoke-RouteBatch delay4 '64' '63,64,65' 'route-plain-line-cold-delay64,route-plain-line-cold' 4
Invoke-RouteBatch delay2 '64' '63,64,65' 'route-plain-line-cold-delay64,route-plain-line-cold' 2
Invoke-RouteBatch slide4 '64' '64' 'route-plain-line-cold-delay1,route-plain-line-cold-delay16,route-plain-line-cold-delay32,route-plain-line-cold-delay48,route-plain-line-cold-delay63' 4
Invoke-RouteBatch long4 '256' '64' 'route-plain-line-cold,route-plain-line-cold-delay256,route-plain-line-cold-up,route-plain-line-cold-up-delay256' 4
Invoke-RouteBatch long2 '256' '64' 'route-plain-line-cold,route-plain-line-cold-delay256,route-plain-line-cold-up,route-plain-line-cold-up-delay256' 2
Invoke-RouteBatch edge4 '14' '72,73,74' 'route-plain-line-cold,route-plain-line-live' 4
Invoke-RouteBatch wave4 '7' '145,146,147' 'route-plain-line-cold,route-plain-line-live' 4
Invoke-RouteBatch wave2 '7' '145,146,147' 'route-plain-line-cold,route-plain-line-live' 2
Invoke-RouteBatch shapes4 '64' '63,64' 'route-plain-flat-cold,route-plain-fan-cold,route-plain-line-cold-up,route-plain-mesh2-cold,route-plain-mesh8-cold' 4
Invoke-RouteBatch work4 '32' '63,64' 'route-plain-mesh16-cold,route-plain-mesh32-cold' 4
Invoke-RouteBatch marker4 '64' '63,64' 'route-plain-line-cold,route-array-line-cold,route-cse-line-cold,route-array-line-live,route-plain-line-live,route-cse-line-live' 4
Invoke-RouteBatch block4 '64' '64' 'route-plain-block32-cold,route-array-block32-cold,route-cse-block32-cold,route-plain-block32-live,route-array-block32-live,route-cse-block32-live' 4
Invoke-RouteBatch split4 '32' '64,65' 'route-array-block1-live,route-array-block2-live,route-array-block32-live,route-array-block63-live' 4
Invoke-RouteBatch half4 '32' '126,127,128' 'route-array-block62-live,route-array-block63-live,route-array-block64-live,route-plain-block63-live' 4
Invoke-RouteBatch place4 '128' '64' 'route-array-block32-live-far,route-array-block32-cold-far,route-plain-block32-live-far,route-array-block32-live' 4
```
