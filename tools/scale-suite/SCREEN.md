# FILTER pays for the records it discards

[Generator](screen.ps1) · [Parameters](README.md#filtering-wide-records) · [All medians and ranges](screen-27f4a7b22.csv)

A formula returning 64 numbers from one row of an 8,192-cell spill took
**315 ms in DNA when FILTER found the row and 7.65 ms when it returned
the very same row through its fallback**. Excel took 5.69 and 4.15 ms.
The DNA gap followed the match as we changed one cell back and forth.
Calculating FILTER once outside MAP reduced DNA time to 9.13 ms.

These are median milliseconds over three trials. Repeat is the last edit
of A1 through 1 → 2 → 1 → 2. DNA used one worker unless marked (4).
Excel reported 16 threads. Compare growth and matched controls within each
engine. Excel includes COM overhead and short times vary.

## Change one digit

Set C2 to 1 and C129 to 2, leaving the intervening cells blank. Enter
`=SEQUENCE(128,64,1+$A$1)` in D2. B1 asks once per field for the value
at its position in the selected record.

```excel
=MAP(SEQUENCE(64),LAMBDA(idx,INDEX(FILTER(D2:BO129,C2:C129=1,D2:BO2),1,idx)))
```

Change `=1` to `=3` in the include test. The fallback is D2:BO2,
so both formulas return 2 through 65 at A1 = 1 and 3 through 66 at A1 = 2.
The `memo` control keeps MAP and the successful match.

```excel
=LET(kept,FILTER(D2:BO129,C2:C129=1,D2:BO2),MAP(SEQUENCE(64),LAMBDA(idx,INDEX(kept,1,idx))))
```

With M fixed at 128 records, doubling N doubles the spill width and
the number of MAP calls. DNA took roughly four times as long per
doubling with a match. With N fixed at 16, multiplying M by eight
cost about seven times as much. Excel repeat time went from
3.22 to 5.69 ms over the eightfold width change. The fallback still
evaluates the mask and the source spill still changes in every case.

At 64 fields the three matching DNA repeats ranged from 282 to 317 ms,
well separated from the fallback's 7 to 9 ms. Median edit dispatch
was under 0.10 ms for both. The full calculations and the four-worker
replays show the same separation.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `screen-rows-fields-spill1` | 8 | 128 | 4.94 | 1.45 | 4.75 | – | 3.22 |
| `screen-rows-fields-spill1` | 16 | 128 | 21.16 | 1.85 | 19.66 | – | 2.60 |
| `screen-rows-fields-spill1` | 32 | 128 | 75.79 | 2.26 | 77.24 | – | 2.35 |
| `screen-rows-fields-spill1` | 64 | 128 | 298.63 | 2.98 | 315.19 | 277.40 | 5.69 |
| `screen-rows-none-spill1` | 8 | 128 | 1.88 | 2.38 | 1.17 | – | 2.76 |
| `screen-rows-none-spill1` | 16 | 128 | 1.94 | 1.74 | 2.22 | – | 2.12 |
| `screen-rows-none-spill1` | 32 | 128 | 3.63 | 2.68 | 4.45 | – | 2.91 |
| `screen-rows-none-spill1` | 64 | 128 | 9.12 | 3.12 | 7.65 | 9.97 | 4.15 |
| `screen-rows-memo-spill1` | 8 | 128 | 1.38 | 1.27 | 1.36 | – | 1.57 |
| `screen-rows-memo-spill1` | 16 | 128 | 2.81 | 3.79 | 2.21 | – | 1.72 |
| `screen-rows-memo-spill1` | 32 | 128 | 4.10 | 1.70 | 3.48 | – | 2.30 |
| `screen-rows-memo-spill1` | 64 | 128 | 10.26 | 2.33 | 9.13 | 7.32 | 3.36 |
| `screen-rows-fields-spill1` | 16 | 256 | 38.05 | 2.15 | 44.86 | – | 2.42 |
| `screen-rows-fields-spill1` | 16 | 512 | 83.55 | 2.22 | 88.46 | – | 3.03 |
| `screen-rows-fields-spill1` | 16 | 1024 | 160.69 | 3.34 | 137.74 | – | 5.65 |
| `screen-rows-fields-spill1` | 16 | 2048 | 360.34 | 5.20 | 310.79 | – | 6.29 |

## Alternate the match in the same workbook

Use `C2:C129=(2*$A$1-1)` for pulse and `C2:C129=(5-2*$A$1)` for reverse.
Pulse matches on 1 and reverse matches on 2. The time tracks whether
FILTER finds a record, including on return to a previous input.

| Case | Engine | Full (1) | Edit (2) | Restore (1) | Repeat (2) |
| --- | --- | ---: | ---: | ---: | ---: |
| pulse | dna | 335.95 | 10.84 | 302.74 | 7.65 |
| pulse | excel | 3.54 | 8.62 | 3.81 | 3.39 |
| reverse | dna | 8.49 | 300.96 | 6.66 | 279.23 |
| reverse | excel | 2.15 | 4.14 | 2.64 | 2.78 |

Transposing the entire problem to select one column preserved the gap.
Splitting the 32-field source into 2, 8, 32 or 128 separate spills left
the matching formula between 79 and 98 ms. The 128-spill fallback
took 10.07 ms.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `screen-rows-pulse-full` | 64 | 128 | 31.02 | 1.81 | 3.76 | – | 1.92 |
| `screen-rows-reverse-full` | 64 | 128 | 3.76 | 1.71 | 35.61 | – | 2.81 |
| `screen-cols-pulse-spill1` | 64 | 128 | 266.07 | 2.40 | 8.08 | 9.68 | 3.64 |
| `screen-cols-reverse-spill1` | 64 | 128 | 7.91 | 2.36 | 307.20 | 265.04 | 4.16 |
| `screen-cols-fields-spill1` | 64 | 128 | 315.97 | 2.56 | 280.47 | – | 2.89 |
| `screen-cols-memo-spill1` | 64 | 128 | 6.76 | 1.84 | 7.04 | – | 4.07 |

## Where the reference becomes an array matters

Binding `data` to D2:BO129 in LET outside MAP left the repeated cost
intact. Adding zero **once** in that binding reduced DNA time from
279.62 to 16.71 ms. Adding it **inside** MAP instead took 658.11 ms.
Excel went the other way for the one-time addition, from 2.93 to
11.58 ms. That reversal also appeared with columns and literal data.
The data here are all numbers. Coercion may change other workbooks.

The source batch repeated the grid's largest matching case and recorded
254.16 ms in DNA and 2.39 ms in Excel. Use the paired controls in each
batch when comparing times.

The same comparison also uses the spill reference D2# (`via`) and
recreates the rectangle from D2 with SEQUENCE inside MAP (`fresh`)
or once in LET (`built`). D2 still generates the full spill.
Narrowing the input with INDEX before each FILTER and using a vector
of positions after one FILTER both avoid the largest cost.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `screen-rows-via-spill1` | 64 | 128 | 312.67 | 2.60 | 265.12 | 257.56 | 3.13 |
| `screen-rows-plus-spill1` | 64 | 128 | 587.44 | 24.53 | 658.11 | 515.14 | 24.96 |
| `screen-rows-bind-spill1` | 64 | 128 | 300.93 | 2.28 | 279.62 | 248.47 | 2.93 |
| `screen-rows-hold-spill1` | 64 | 128 | 16.02 | 9.67 | 16.71 | 15.17 | 11.58 |
| `screen-rows-fresh-spill1` | 64 | 128 | 101.34 | 8.63 | 105.01 | 105.07 | 10.21 |
| `screen-rows-built-spill1` | 64 | 128 | 8.96 | 11.91 | 8.83 | 7.68 | 11.81 |
| `screen-rows-fields-spill1` | 64 | 128 | 272.81 | 2.10 | 254.16 | 273.94 | 2.39 |
| `screen-rows-narrow-spill1` | 64 | 128 | 9.51 | 2.36 | 9.88 | – | 3.84 |
| `screen-rows-points-spill1` | 64 | 128 | 2.75 | 1.89 | 3.25 | – | 2.49 |
| `screen-rows-project-spill1` | 64 | 128 | 7.40 | 2.32 | 7.90 | – | 2.90 |
| `screen-cols-bind-spill1` | 64 | 128 | 237.33 | 2.23 | 226.22 | – | 3.27 |
| `screen-cols-hold-spill1` | 64 | 128 | 14.75 | 9.68 | 16.04 | – | 10.12 |
| `screen-rows-plus-full` | 64 | 128 | 332.35 | 23.75 | 307.94 | – | 22.96 |
| `screen-rows-bind-full` | 64 | 128 | 28.55 | 1.97 | 32.10 | – | 1.81 |
| `screen-rows-hold-full` | 64 | 128 | 10.49 | 10.22 | 9.02 | – | 10.53 |

## Keep the mask and the used extent fixed

Here the source is literal and B1 adds A1 to the result. Move the
126 discarded interior records just outside the referenced area
(`full` → `away`). The formula, mask, values present in the workbook
and used extent stay the same. DNA repeat fell from 36.35 to 5.19 ms.
The intermediate cases put progressively more discarded records inside.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `screen-rows-fields-ends` | 64 | 128 | 6.02 | 2.46 | 4.89 | – | 1.90 |
| `screen-rows-fields-fill8` | 64 | 128 | 5.95 | 1.74 | 8.07 | – | 1.70 |
| `screen-rows-fields-fill32` | 64 | 128 | 11.35 | 1.86 | 10.72 | – | 1.77 |
| `screen-rows-fields-fill64` | 64 | 128 | 20.20 | 2.28 | 17.63 | – | 1.64 |
| `screen-rows-fields-fill96` | 64 | 128 | 26.98 | 1.95 | 29.34 | – | 3.11 |
| `screen-rows-fields-full` | 64 | 128 | 27.38 | 1.95 | 36.35 | – | 1.82 |
| `screen-rows-fields-away` | 64 | 128 | 5.12 | 1.58 | 5.19 | – | 1.77 |
| `screen-cols-fields-full` | 64 | 128 | 34.11 | 1.67 | 37.56 | – | 1.60 |
| `screen-cols-fields-away` | 64 | 128 | 5.81 | 1.48 | 5.27 | – | 1.78 |

## Remove MAP altogether

One FILTER for 128 fields from 1,024 records took 102.65 ms versus
39.07 ms for the fallback. Directly referencing the first row took
41.30 ms. All three times include rebuilding the 131,072-cell source.
The `flip` control switches between the two ends and subtracts the
known offset to check the returned values. The final rows repeat
the placement test with literal records and one FILTER.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `screen-rows-first-spill1` | 128 | 1024 | 103.46 | 11.77 | 102.65 | 101.63 | 21.39 |
| `screen-rows-direct-spill1` | 128 | 1024 | 41.46 | 10.11 | 41.30 | 36.08 | 18.95 |
| `screen-rows-miss-spill1` | 128 | 1024 | 41.54 | 10.19 | 39.07 | 39.59 | 19.07 |
| `screen-rows-flip-spill1` | 128 | 1024 | 101.90 | 9.64 | 103.04 | 132.35 | 18.98 |
| `screen-cols-first-spill1` | 128 | 1024 | 127.38 | 16.71 | 128.07 | – | 21.10 |
| `screen-cols-direct-spill1` | 128 | 1024 | 65.69 | 13.39 | 61.00 | – | 20.39 |
| `screen-cols-miss-spill1` | 128 | 1024 | 65.89 | 13.94 | 67.15 | – | 20.11 |
| `screen-cols-flip-spill1` | 128 | 1024 | 126.68 | 16.14 | 130.06 | – | 18.11 |
| `screen-rows-first-ends` | 64 | 1024 | 0.91 | 1.22 | 0.76 | – | 1.34 |
| `screen-rows-first-full` | 64 | 1024 | 4.09 | 1.06 | 4.57 | – | 1.34 |
| `screen-rows-first-away` | 64 | 1024 | 0.74 | 1.13 | 1.26 | – | 1.42 |

## Source lead

[FILTER](../../crates/calc-func/src/catalogue/arrays.rs#L234) already
knows which rows and columns survived. For a held array it indexes
the selected offsets. For a reference with any match,
[chosen_cells](../../crates/calc-func/src/catalogue/arrays.rs#L319)
allocates just the selected output but passes the entire reference to
[read_reference](../../crates/calc-func/src/catalogue/aggregate.rs#L1299).
Its callback searches the kept row and column lists for each visited
cell. No match bypasses that step.

For dense references this is consistent with visiting N × M cells
for each of N calls, even though each call keeps just N cells.
The formula itself asks for repeated filtering. The single-call and
placement controls isolate the extra cost of discarded data within
each call. These timings do not establish exact visit counts or how
Excel implements FILTER.


## Verification and reproduction

The 780 paired trials covered 260 batch settings and
254 distinct shape and size combinations. Four-worker replays added
72 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. DNA checked the saved values on reopening and after
recalculation. All five DNA publication counts matched one output formula plus the number of source spills. Excel also checked the next B cell was blank. No navigation was timed.

* Windows checkout `27f4a7b22` used the optimized native perf build
  from `14a46e444`.
  The engine, FILTER implementation and benchmark sources matched. Changes to structured table references, clipboard operations and UI were outside this workload.
  SHA-256 `7987AA23EEA294CE04AA3C76F1BEA4656ADC9B60D499A3383212C2E20DE5BB34`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 99.4 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-ScreenBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Rank -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/screen-$Id"
}
Invoke-ScreenBatch grid '8,16,32,64' '16,64,128' 'screen-rows-fields-spill1,screen-rows-none-spill1,screen-rows-memo-spill1' 1
Invoke-ScreenBatch records '16' '256,512,1024,2048' 'screen-rows-fields-spill1,screen-rows-none-spill1,screen-rows-memo-spill1,screen-rows-narrow-spill1,screen-rows-project-spill1,screen-rows-points-spill1' 1
Invoke-ScreenBatch axis '16,32,64' '128' 'screen-cols-fields-spill1,screen-cols-none-spill1,screen-cols-memo-spill1,screen-cols-narrow-spill1,screen-cols-project-spill1,screen-cols-points-spill1' 1
Invoke-ScreenBatch alternating '16,64' '128' 'screen-rows-pulse-spill1,screen-rows-reverse-spill1,screen-rows-pulse-full,screen-rows-reverse-full,screen-cols-pulse-spill1,screen-cols-reverse-spill1,screen-cols-pulse-full,screen-cols-reverse-full' 1
Invoke-ScreenBatch field '8,32,64' '128' 'screen-rows-fields-full,screen-rows-none-full,screen-rows-narrow-full,screen-rows-project-full,screen-rows-points-full,screen-rows-memo-full,screen-rows-fields-ends,screen-rows-none-ends,screen-rows-narrow-ends,screen-rows-project-ends,screen-rows-points-ends,screen-rows-memo-ends' 1
Invoke-ScreenBatch controls '64' '128' 'screen-rows-first-spill1,screen-rows-miss-spill1,screen-rows-last-spill1,screen-rows-flip-spill1,screen-rows-index-spill1,screen-rows-direct-spill1,screen-rows-copy-spill1,screen-rows-hash-spill1,screen-rows-sort-spill1,screen-rows-narrow-spill1,screen-rows-points-spill1,screen-rows-project-spill1' 1
Invoke-ScreenBatch band '32' '128' 'screen-rows-fields-spill2,screen-rows-none-spill2,screen-rows-memo-spill2,screen-rows-fields-spill8,screen-rows-none-spill8,screen-rows-memo-spill8,screen-rows-fields-spill32,screen-rows-none-spill32,screen-rows-memo-spill32,screen-rows-fields-spill128,screen-rows-none-spill128,screen-rows-memo-spill128' 1
Invoke-ScreenBatch inside '64' '128' 'screen-rows-fields-ends,screen-rows-fields-fill1,screen-rows-fields-fill8,screen-rows-fields-fill32,screen-rows-fields-fill64,screen-rows-fields-fill96,screen-rows-fields-fill125,screen-rows-fields-full,screen-rows-fields-away,screen-cols-fields-ends,screen-cols-fields-fill1,screen-cols-fields-fill8,screen-cols-fields-fill32,screen-cols-fields-fill64,screen-cols-fields-fill96,screen-cols-fields-fill125,screen-cols-fields-full,screen-cols-fields-away' 1
Invoke-ScreenBatch literal '64' '128,512,1024' 'screen-rows-first-ends,screen-rows-first-full,screen-rows-first-away,screen-cols-first-ends,screen-cols-first-full,screen-cols-first-away' 1
Invoke-ScreenBatch compare '64' '1024' 'screen-rows-miss-full,screen-rows-last-full,screen-rows-flip-full,screen-rows-index-full,screen-rows-direct-full,screen-rows-copy-full,screen-rows-sort-full' 1
Invoke-ScreenBatch wide '128' '128,512,1024' 'screen-rows-first-spill1,screen-rows-direct-spill1,screen-rows-miss-spill1,screen-rows-flip-spill1,screen-cols-first-spill1,screen-cols-direct-spill1,screen-cols-miss-spill1,screen-cols-flip-spill1' 1
Invoke-ScreenBatch tile '128' '512' 'screen-rows-first-spill4,screen-rows-direct-spill4,screen-rows-first-spill16,screen-rows-direct-spill16,screen-rows-first-spill64,screen-rows-direct-spill64,screen-rows-first-spill128,screen-rows-direct-spill128' 1
Invoke-ScreenBatch source '8,32,64' '128' 'screen-rows-via-spill1,screen-rows-plus-spill1,screen-rows-bind-spill1,screen-rows-hold-spill1,screen-rows-fresh-spill1,screen-rows-built-spill1,screen-rows-fields-spill1' 1
Invoke-ScreenBatch turn '64' '128' 'screen-cols-via-spill1,screen-cols-plus-spill1,screen-cols-bind-spill1,screen-cols-hold-spill1,screen-cols-fresh-spill1,screen-cols-built-spill1,screen-cols-fields-spill1' 1
Invoke-ScreenBatch cache '64' '128' 'screen-rows-plus-full,screen-rows-bind-full,screen-rows-hold-full' 1
Invoke-ScreenBatch grid4 '64' '128' 'screen-rows-fields-spill1,screen-rows-none-spill1,screen-rows-memo-spill1' 4
Invoke-ScreenBatch field4 '64' '128' 'screen-rows-fields-full,screen-rows-none-full,screen-rows-memo-full,screen-rows-fields-ends,screen-rows-none-ends,screen-rows-memo-ends' 4
Invoke-ScreenBatch alternating4 '64' '128' 'screen-rows-pulse-spill1,screen-rows-reverse-spill1,screen-cols-pulse-spill1,screen-cols-reverse-spill1' 4
Invoke-ScreenBatch wide4 '128' '1024' 'screen-rows-first-spill1,screen-rows-direct-spill1,screen-rows-miss-spill1,screen-rows-flip-spill1' 4
Invoke-ScreenBatch source4 '64' '128' 'screen-rows-via-spill1,screen-rows-plus-spill1,screen-rows-bind-spill1,screen-rows-hold-spill1,screen-rows-fresh-spill1,screen-rows-built-spill1,screen-rows-fields-spill1' 4
```
