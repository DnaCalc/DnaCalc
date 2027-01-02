# The order of failed name lookups changes recalculation time

[Generator](trace.ps1) · [Parameters](README.md#tracking-names-read-through-indirect) · [All medians and ranges](trace-8b96da2b2.csv)

A sheet with only A1 and one formula in B1 took **1,104 ms** in DNA
to recalculate 8,192 failed INDIRECT lookups. Dividing the same work
among 64 spills took **98 ms**. Excel took 74.07 and 74.95 ms respectively.
There were no defined names in this workbook.

The strongest clue comes from a different pair below. Keeping the same
names, lookup counts and results, we reversed the order of first use.
The cost of repeating a missing name depended on how early it had
first appeared in the formula.

Tables give median milliseconds over three trials. Repeat is the last
edit of A1 through 1 → 2 → 1 → 2. DNA used one worker unless indicated
by (4). Excel reported 16 calculation threads and includes COM overhead.
Use the matched comparisons within each engine.

## Reproduce with two cells

Set A1 to 1 and put this formula in B1 on a new sheet without defined names.

```excel
=MAP(SEQUENCE(8192,1,1),LAMBDA(idx,idx+(IFERROR(INDIRECT("Bad_"&(10000+(1+MOD(idx-1,8192)))),-1)+1)))+$A$1
```

Changing A1 to 2 must return 3 through 8,194. Replace the final 8192
inside MOD by 1 to ask for the same missing name on every call.
DNA repeat fell to 75.39 ms. Both formulas perform 8,192 text
constructions, lookups and error recoveries with nine-character keys.

The sweep below always uses distinct keys. The block control starts a
new MAP every 128 rows, retaining the same global sequence of lookups.
N counts outputs and M counts possible keys. M is 4,096 up to
4,096 outputs and 8,192 thereafter. Each case uses the first N keys.

| Outputs | DNA full | DNA repeat | DNA repeat range | DNA repeat in blocks | Excel repeat | Excel repeat in blocks |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 256 | 4.36 | 4.58 | 3.26–6.35 | 3.32 | 5.15 | 3.96 |
| 1024 | 20.61 | 22.97 | 19.30–28.52 | 12.57 | 12.33 | 12.58 |
| 2048 | 54.55 | 63.31 | 55.24–65.91 | 23.85 | 20.43 | 20.68 |
| 4096 | 201.09 | 208.65 | 205.82–212.71 | 50.27 | 37.39 | 36.92 |
| 4608 | 223.75 | 236.81 | 216.41–249.15 | 51.90 | 49.80 | 45.37 |
| 5120 | 296.76 | 293.78 | 276.03–357.85 | 62.31 | 58.56 | 62.93 |
| 5632 | 311.66 | 303.23 | 301.27–311.29 | 62.71 | 51.44 | 55.00 |
| 6144 | 413.14 | 390.84 | 347.35–397.66 | 74.11 | 58.05 | 64.87 |
| 6656 | 449.07 | 447.06 | 420.73–492.01 | 77.74 | 62.87 | 70.12 |
| 7168 | 539.74 | 752.68 | 591.11–927.76 | 85.11 | 71.19 | 68.92 |
| 7680 | 593.20 | 926.20 | 796.85–994.50 | 82.62 | 68.25 | 75.26 |
| 8192 | 802.10 | 1229.14 | 1053.88–1236.87 | 108.11 | 81.94 | 69.37 |

Full calculation at 4,096 outputs took 201 ms. At 8,192 it took
802 ms. That growth is close to quadratic over this interval.
Later edits at the top end were more variable and often slower than
full calculation. The 512-row steps show the increase most clearly
above 6,656 outputs. These trials do not establish a fixed threshold. The following independent batch repeats the
largest case at several block sizes. Its median edit dispatch was
below 0.2 ms for both one spill and 64 spills.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `trace-empty` | 8192 | 8192 | 704.80 | 78.30 | 1104.22 | 1064.07 | 74.07 |
| `trace-empty-b128` | 8192 | 8192 | 94.73 | 75.20 | 97.98 | 88.51 | 74.95 |
| `trace-empty-b512` | 8192 | 8192 | 118.94 | 68.90 | 122.67 | 111.05 | 68.21 |
| `trace-empty-b2048` | 8192 | 8192 | 220.29 | 71.31 | 207.73 | 206.82 | 74.37 |
| `trace-empty-b4096` | 8192 | 8192 | 353.74 | 67.63 | 376.01 | 350.27 | 75.63 |

## Reverse the first pass, keep the remaining lookups identical

For `flip`, take the formula above and replace `(1+MOD(idx-1,8192))`
by `IF(idx<=4096,IF($A$1=1,idx,4097-idx),1)`. This batch also
contains 4,096 valid Key_ names. All Bad_ names remain absent.

* A1 = 1 tries keys 1 to 4,096 and then repeats key 1 another 4,096 times.
* A1 = 2 tries keys 4,096 down to 1, then makes the same 4,096 calls for key 1.
* `flop` changes the repeated key to 4,096. The slow phase switches
  to A1 = 1. `found` uses the flip order with valid names and checks
  the returned IDs individually.

| Case | N | M | Engine | Full (1) | Edit (2) | Restore (1) | Repeat (2) |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: |
| flip | 8192 | 4096 | dna | 212.37 | 443.45 | 232.13 | 517.66 |
| flip | 8192 | 4096 | excel | 74.09 | 72.15 | 71.51 | 82.45 |
| flop | 8192 | 4096 | dna | 419.50 | 241.35 | 463.34 | 232.91 |
| flop | 8192 | 4096 | excel | 73.64 | 77.63 | 84.34 | 81.05 |
| found | 8192 | 4096 | dna | 195.50 | 231.85 | 202.80 | 244.58 |
| found | 8192 | 4096 | excel | 266.29 | 276.38 | 248.40 | 292.85 |

At M = 2,048 the flip and flop formulas are identical in effect
through output 2,048. The gap emerges when they start repeating
one missing key. At A1 = 2, flip repeats the last key encountered
and flop repeats the first. The fixed-order early and late controls
also separated on DNA. At 4,096 outputs and 2,048 distinct keys they
took 73.74 and 137.83 ms on repeat. Excel recorded
41.07 and 36.59 ms respectively.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `trace-flip` | 1024 | 2048 | 18.77 | 9.00 | 20.26 | – | 9.93 |
| `trace-flip` | 2048 | 2048 | 56.35 | 18.84 | 55.38 | – | 19.75 |
| `trace-flip` | 3072 | 2048 | 60.09 | 27.27 | 87.12 | – | 27.83 |
| `trace-flip` | 6144 | 2048 | 93.32 | 58.28 | 190.28 | – | 55.76 |
| `trace-flop` | 1024 | 2048 | 19.20 | 10.09 | 19.54 | – | 10.89 |
| `trace-flop` | 2048 | 2048 | 52.38 | 17.37 | 54.16 | – | 19.20 |
| `trace-flop` | 3072 | 2048 | 93.25 | 26.79 | 68.85 | – | 28.78 |
| `trace-flop` | 6144 | 2048 | 198.31 | 69.75 | 98.46 | – | 63.09 |
| `trace-flip` | 4096 | 2048 | 67.97 | 38.31 | 127.99 | 112.51 | 38.25 |
| `trace-flop` | 4096 | 2048 | 121.11 | 37.11 | 74.09 | 75.19 | 36.36 |
| `trace-flip` | 8192 | 2048 | 113.57 | 72.90 | 258.83 | – | 74.01 |
| `trace-flop` | 8192 | 2048 | 263.92 | 81.24 | 111.81 | – | 65.70 |

## Vary the number of distinct names

Hold N at 8,192 and change only the divisor M. The empty workbook
still contains just A1 and the B1 formula for each single-spill case.
Once M reaches 128, each block of the control encounters exactly
128 distinct keys.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `trace-empty` | 8192 | 1 | 78.03 | 84.51 | 75.39 | – | 87.40 |
| `trace-empty` | 8192 | 512 | 96.55 | 71.00 | 105.03 | – | 77.73 |
| `trace-empty` | 8192 | 2048 | 169.86 | 88.87 | 173.91 | – | 72.86 |
| `trace-empty` | 8192 | 4096 | 327.29 | 75.70 | 298.97 | – | 78.24 |
| `trace-empty` | 8192 | 6144 | 444.69 | 77.10 | 436.15 | – | 74.36 |
| `trace-empty-b128` | 8192 | 1 | 75.90 | 78.42 | 78.98 | – | 74.10 |
| `trace-empty-b128` | 8192 | 512 | 89.06 | 80.65 | 87.44 | – | 78.66 |
| `trace-empty-b128` | 8192 | 2048 | 91.83 | 74.39 | 101.84 | – | 69.80 |
| `trace-empty-b128` | 8192 | 4096 | 101.50 | 73.44 | 91.57 | – | 68.23 |
| `trace-empty-b128` | 8192 | 6144 | 92.10 | 74.29 | 90.20 | – | 81.47 |

With definitions present, `pulse` alternates distinct misses and one
repeated miss, and `reverse` does the opposite. `switch` goes from successful
lookups to failures and back, checking for stale values on every edit.

| Case | N | M | Engine | Full (1) | Edit (2) | Restore (1) | Repeat (2) |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: |
| pulse | 4096 | 4096 | dna | 196.51 | 36.43 | 195.54 | 38.19 |
| pulse | 4096 | 4096 | excel | 35.61 | 42.73 | 37.05 | 39.19 |
| reverse | 4096 | 4096 | dna | 35.98 | 193.51 | 38.21 | 202.01 |
| reverse | 4096 | 4096 | excel | 36.51 | 42.92 | 38.47 | 35.51 |
| switch | 8192 | 8192 | dna | 390.09 | 897.94 | 421.57 | 1089.64 |
| switch | 8192 | 8192 | excel | 2245.54 | 113.88 | 2426.26 | 80.73 |

## Successful names reverse the comparison

The same workbook can change which engine is slower. In the switch
case above, A1 = 1 uses 8,192 valid names and A1 = 2 uses 8,192 absent
names. Excel's cost grew much faster on the successful path. In the
separate keys sweep with 4,096 declarations, Excel took 17.74, 61.46
and 259.57 ms for 1,024, 2,048 and 4,096 successful calls. DNA took
22.34, 57.24 and 128.19 ms. Absolute time depends on the environment.
The evidence for excessive growth in DNA is clearest for misses.

Here M names point at M numbered cells. The `alias` case points
every name to C1 instead. With 8,192 lookups it still took 282 ms.
Using INDIRECT to read 8,192 distinct cell addresses took 76 ms.
A single successful name repeated many times showed little sensitivity
to how many unused names were declared. At 2,048 outputs and 4,096 names,
the two DNA medians were 7.05 and 6.78 ms for the last name and C1
respectively.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `trace-miss` | 8192 | 8192 | 827.98 | 79.28 | 1337.87 | – | 81.05 |
| `trace-miss-b128` | 8192 | 8192 | 127.13 | 84.18 | 108.17 | – | 91.37 |
| `trace-keys` | 8192 | 8192 | 347.27 | 2009.74 | 398.89 | – | 1718.76 |
| `trace-keys-b128` | 8192 | 8192 | 204.38 | 1737.81 | 180.61 | – | 1873.09 |
| `trace-alias` | 8192 | 8192 | 289.70 | 2181.60 | 282.09 | – | 2143.34 |
| `trace-address` | 8192 | 8192 | 84.48 | 34.36 | 76.41 | – | 38.03 |
| `trace-miss` | 4096 | 4096 | 295.87 | 46.01 | 188.17 | 181.72 | 39.13 |
| `trace-address` | 4096 | 4096 | 41.33 | 16.82 | 38.01 | 40.48 | 14.48 |
| `trace-keys` | 4096 | 4096 | 126.08 | 232.54 | 128.19 | 114.37 | 259.57 |
| `trace-miss-rows` | 4096 | 4096 | 69.06 | 41.36 | 63.08 | – | 48.02 |
| `trace-keys-rows` | 4096 | 4096 | 109.30 | 282.03 | 107.74 | – | 300.08 |
| `trace-address-rows` | 4096 | 4096 | 53.45 | 17.53 | 53.55 | – | 19.42 |
| `trace-alias-rows` | 4096 | 4096 | 88.10 | 268.04 | 95.53 | – | 282.45 |

## Source lead

[SnapshotCatalog::name_proof](../../crates/calc-engine/src/read.rs#L584)
records how a name resolved, including failed probes. It
[searches earlier lookups in order](../../crates/calc-engine/src/read.rs#L626)
before adding a new one. Two misses both have no resolved name, so
the comparison proceeds to the probe lists. Repeating the first or
last name can mean very different amounts of work. During
[dependency recording](../../crates/calc-engine/src/recalc.rs#L9742)
another membership check searches the accumulated name proofs.

A linear scan for each new key would make N distinct lookups within
one formula require roughly N²/2 comparisons. The order reversal and
block-size results fit this explanation. The measurements include all
calculation and publication work and do not count comparisons or
assign time to either loop.


## Verification and reproduction

The 489 paired trials covered 163 batch settings and
160 distinct shape and size combinations. Four-worker replays added
39 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. DNA checked the saved values on reopening and after
recalculation. All five DNA publication counts matched the number of B formulas.
Excel also checked for a blank cell below the spills. IFERROR checks the
fallback value here, so the error code itself is unobserved. No navigation
was timed.

* Windows checkout `8b96da2b2` used the optimized native perf build
  from `14a46e444`.
  The calculation engine, name lookup and benchmark sources matched.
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
  and edit times. DNA process peak private memory reached 34.3 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-TraceBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Names -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/trace-$Id"
}
Invoke-TraceBatch grid '256,1024,2048,4096' '4096' 'trace-empty,trace-empty-b128,trace-miss,trace-address,trace-keys' 1
Invoke-TraceBatch order '4096' '64,512,1024,2048' 'trace-early,trace-late,trace-flip,trace-flop,trace-found' 1
Invoke-TraceBatch toggle '512,2048,4096' '4096' 'trace-switch,trace-pulse,trace-reverse,trace-rotate' 1
Invoke-TraceBatch keyspace '4096' '1,64,512,2048' 'trace-empty,trace-miss,trace-keys,trace-alias,trace-address' 1
Invoke-TraceBatch held '2048' '16,2048,4096' 'trace-direct,trace-first,trace-last,trace-bare,trace-index' 1
Invoke-TraceBatch partition '4096' '4096' 'trace-empty-b32,trace-empty-b512,trace-empty-b2048,trace-empty-rows,trace-miss-rows,trace-keys-rows,trace-address-rows,trace-alias-rows,trace-miss-b128,trace-keys-b128,trace-address-b128,trace-alias-b128,trace-alias' 1
Invoke-TraceBatch unroll '4608,5120,6144,7168,8192' '8192' 'trace-empty,trace-empty-b128,trace-empty-b2048' 1
Invoke-TraceBatch high '8192' '8192' 'trace-miss,trace-miss-b128,trace-keys,trace-keys-b128,trace-alias,trace-address,trace-switch' 1
Invoke-TraceBatch skew '8192' '2048,4096' 'trace-flip,trace-flop,trace-found' 1
Invoke-TraceBatch scale '8192' '8192' 'trace-empty,trace-empty-b128,trace-empty-b512,trace-empty-b2048,trace-empty-b4096' 1
Invoke-TraceBatch tails '1027' '256' 'trace-empty-b8,trace-keys-b8,trace-switch-rows,trace-found-rows,trace-flip-rows,trace-flop-rows' 1
Invoke-TraceBatch tailLength '1024,2048,3072,6144' '2048' 'trace-flip,trace-flop' 1
Invoke-TraceBatch distinct '8192' '1,512,2048,4096,6144' 'trace-empty,trace-empty-b128' 1
Invoke-TraceBatch limit '5632,6656,7680' '8192' 'trace-empty,trace-empty-b128' 1
Invoke-TraceBatch grid4 '4096' '4096' 'trace-empty,trace-empty-b128,trace-miss,trace-address,trace-keys' 4
Invoke-TraceBatch order4 '4096' '2048' 'trace-flip,trace-flop,trace-found' 4
Invoke-TraceBatch scale4 '8192' '8192' 'trace-empty,trace-empty-b128,trace-empty-b512,trace-empty-b2048,trace-empty-b4096' 4
```
