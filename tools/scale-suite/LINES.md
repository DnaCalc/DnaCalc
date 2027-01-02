# An edit republishes spills that have no reference to the changed cell

[Generator](lines.ps1) · [Parameters](README.md#spill-placement-and-line-scans) · [Medians and ranges](lines-6c414addf.csv)

## Moving an unrelated spill two columns

An A1 edit changes five formula results. With a constant SEQUENCE
in E2, DNA took **72.78 ms** on the repeated edit. Moving just
that SEQUENCE to C2 brought the time to **0.23 ms**.
Excel took 1.59 and 1.28 ms.
The spill is 262,144 rows tall in both files. No formula reads it.

To reproduce, put 1 in A1 and enter the following formulas.

| Cell | Formula |
| --- | --- |
| D2 | `=SEQUENCE(1,1,$A$1)` |
| B1 through B4 | `=ROW()+$D$2` |
| E2 or C2 | `=SEQUENCE(262144)` |

Change A1 to 2, then back to 1 and again to 2. D2 always occupies one
cell. DNA published six formula results per edit with the spill to
the right and five with it to the left. The extra publication comes
with a cost close to a full calculation. The dispatch portion of the
72.78 ms edit was only 0.11 ms.
Across all three trials the fastest repeat on the right was
71.23 ms and the slowest on the left was 0.23 ms.

All times are median milliseconds over three trials unless marked
otherwise. Repeat is the final edit. DNA used one worker unless
specified. Excel reported 16 threads and timings include COM calls.

| Height | DNA across | DNA left | Excel across | Excel left |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 0.11 | 0.10 | 1.60 | 1.26 |
| 2 | 0.40 | 0.12 | 1.38 | 1.54 |
| 128 | 0.32 | 0.11 | 1.92 | 1.35 |
| 4,096 | 1.55 | 0.22 | 1.75 | 1.23 |
| 65,536 | 21.56 | 0.25 | 1.61 | 1.56 |
| 262,144 | 72.78 | 0.23 | 1.59 | 1.28 |

Increasing the height 64-fold from 4,096 to 262,144 multiplied DNA's
repeat time on the right by 47.0. There is no comparable trend
on the left. These are observations over the measured sizes.
Excel timings alone cannot tell us what it recalculated.

## Same calculation, different formula metadata

In the generated workbooks `one`, `plain` and `cse` all store
`=$A$1+0` in D2. Only `one` marks it as a dynamic array. The edit
still cost 79.74 ms there, compared with 0.07 ms
for the ordinary formula. Moving the constant array to a different
sheet also avoided the extra publication. The `verify` variants add
a read of the last spill cell to B1 and check its value on every pass.

N counts B outputs, M is the length of each constant spill.
Published counts DNA formula results on the repeated edit, including
the driver. Full and repeat columns show worker counts in parentheses.
A dash means no four-worker replay.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `probe-dyn-across` | 4 | 65536 | 6 | 21.32 | 9.26 | 21.56 | 20.91 | 1.61 |
| `probe-dyn-left` | 4 | 65536 | 5 | 22.27 | 8.64 | 0.25 | 0.27 | 1.56 |
| `probe-dyn-away` | 4 | 65536 | 5 | 20.92 | 8.55 | 0.09 | 0.23 | 1.53 |
| `probe-one-across` | 4 | 65536 | 6 | 20.91 | 10.75 | 22.01 | 17.87 | 1.78 |
| `probe-plain-across` | 4 | 65536 | 5 | 18.89 | 9.40 | 0.10 | 0.08 | 1.63 |
| `probe-cse-across` | 4 | 65536 | 5 | 18.88 | 9.37 | 0.10 | – | 1.51 |
| `probe-dyn-across` | 4 | 262144 | 6 | 80.49 | 37.74 | 72.78 | – | 1.59 |
| `probe-dyn-left` | 4 | 262144 | 5 | 67.53 | 29.63 | 0.23 | – | 1.28 |
| `probe-dyn-away` | 4 | 262144 | 5 | 71.97 | 30.24 | 0.08 | – | 1.82 |
| `probe-one-across` | 4 | 262144 | 6 | 75.23 | 32.26 | 79.74 | – | 2.26 |
| `probe-plain-across` | 4 | 262144 | 5 | 78.42 | 32.21 | 0.07 | – | 1.41 |
| `probe-dyn-across-verify` | 4 | 262144 | 6 | 70.65 | 35.06 | 72.43 | – | 1.74 |
| `probe-dyn-away-verify` | 4 | 262144 | 5 | 74.44 | 33.91 | 0.10 | – | 1.35 |

## A one-cell boundary in both directions

Move the driver to D32768. Start the constant SEQUENCE at E1.
Extending its bottom from E32767 to E32768 took DNA from
**0.13 to 9.34 ms**. Excel took 1.18 and 1.50 ms.
The spill never covers the driver. It ends in the next column.
With just D2 and E2 as the two anchors, changing the spill height
from one cell to two also increases publications from five to six.
That is the first height with a spill child.

Holding length fixed and moving the driver by one cell gives the
same boundary. With a vertical spill at E1 use the row in `rR`.
With a horizontal spill starting at C3 use the column number in
`xX` for the driver in row 2. A 4,096-cell horizontal spill ends
in column 4,098. The CSV also tests both boundaries at length eight.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `probe-dyn-above-r32768` | 4 | 32767 | 5 | 9.77 | 4.53 | 0.13 | – | 1.18 |
| `probe-dyn-above-r32768` | 4 | 32768 | 6 | 8.53 | 4.94 | 9.34 | – | 1.50 |
| `probe-dyn-above-r32768` | 4 | 32769 | 6 | 9.24 | 6.73 | 8.92 | – | 2.14 |
| `probe-dyn-above-r4095` | 4 | 4096 | 6 | 1.41 | 1.62 | 1.57 | – | 1.32 |
| `probe-dyn-above-r4096` | 4 | 4096 | 6 | 1.60 | 1.48 | 1.31 | 1.75 | 1.38 |
| `probe-dyn-above-r4097` | 4 | 4096 | 5 | 1.58 | 2.09 | 0.10 | 0.12 | 1.24 |
| `probe-dyn-lower-x4097` | 4 | 4096 | 6 | 1.33 | 1.26 | 1.46 | – | 1.28 |
| `probe-dyn-lower-x4098` | 4 | 4096 | 6 | 1.47 | 1.61 | 1.36 | 1.55 | 1.18 |
| `probe-dyn-lower-x4099` | 4 | 4096 | 5 | 1.45 | 1.39 | 0.10 | 0.19 | 1.25 |

Distance alone did little. The edit still published six results
with the constant array in XFD50000 (`remote`), or at F2 behind
a literal zero at E2 (`wall`). With 64 independent spills of
2,048 cells each, the dynamic driver published 69 results instead
of five. The only changed values were still D2 and the four B cells.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `probe-dyn-lower` | 4 | 32768 | 5 | 9.30 | 4.34 | 0.08 | – | 1.46 |
| `probe-dyn-wall` | 4 | 32768 | 6 | 9.41 | 7.08 | 9.26 | – | 1.79 |
| `probe-dyn-remote` | 4 | 32768 | 6 | 9.10 | 6.66 | 9.57 | – | 2.63 |
| `probe-plain-remote` | 4 | 32768 | 5 | 8.52 | 4.74 | 0.08 | – | 1.20 |
| `probe-dyn-across-k4` | 4 | 2048 | 9 | 3.94 | 3.23 | 2.89 | – | 1.42 |
| `probe-dyn-across-k16` | 4 | 2048 | 21 | 10.07 | 2.94 | 11.00 | – | 1.51 |
| `probe-dyn-across-k64` | 4 | 2048 | 69 | 35.59 | 12.16 | 35.22 | 30.11 | 2.18 |
| `probe-plain-across-k64` | 4 | 2048 | 5 | 31.74 | 12.36 | 0.19 | 0.22 | 1.18 |
| `probe-dyn-away-k64` | 4 | 2048 | 5 | 38.92 | 10.54 | 0.21 | 0.24 | 1.35 |

## A two-cell spill carries the effect to the left

Start on a fresh sheet with just the original A1, D2 and B cells.
Put `=SEQUENCE(1,2)` in C3
and `=SEQUENCE(65536)` in C4. Neither new formula has any references.
The large spill is now entirely left of D2, but DNA publishes seven
results in **19.80 ms**. Changing only the width at C3 to 1
drops that to five results in **0.11 ms**. Excel took
2.39 and 2.09 ms.

The same effect travels through 32 successive two-cell formulas.
Each one starts one column left and one row below the previous
anchor. The last starts in column C. The tall spill starts below
it. Shortening step 16 stops the extra publications there. The
count falls from 38 to 20, exactly the driver, four readers and
the first 15 steps. No link formula refers to another one.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `chain-dyn-k1` | 4 | 65536 | 7 | 18.59 | 9.19 | 19.80 | – | 2.39 |
| `chain-dyn-k1-s1` | 4 | 65536 | 5 | 18.54 | 9.70 | 0.11 | – | 2.09 |
| `chain-dyn-k32` | 4 | 65536 | 38 | 19.17 | 10.34 | 18.94 | 27.15 | 1.36 |
| `chain-dyn-k32-s16` | 4 | 65536 | 20 | 17.90 | 10.46 | 0.51 | 0.57 | 1.23 |
| `chain-dyn-k32-s32` | 4 | 65536 | 36 | 19.80 | 9.34 | 0.77 | – | 1.05 |
| `chain-plain-k32` | 4 | 65536 | 5 | 20.25 | 9.88 | 0.15 | 0.44 | 1.20 |
| `chain-dyn-k32-verify` | 4 | 65536 | 38 | 19.20 | 8.74 | 17.67 | – | 1.23 |
| `chain-dyn-k32-s16-verify` | 4 | 65536 | 20 | 19.16 | 8.01 | 0.38 | – | 1.54 |

## How this showed up in BYROW and BYCOL

The initial comparison reduced the lines of a rectangular spill
at C1. Moving it to another sheet made the edits cheaper. Replacing
the whole reduction with just `=SEQUENCE(128)+$A$1` in B1 left
the placement penalty in place (`detached`). Splitting this output
into ordinary scalar formulas also removed most of the cost.

Here N counts lines and M counts cells per line. `hash` uses C1#
and `away` puts C1 on another sheet. `live` changes the source with
A1, so both anchors must then update. The CSV includes direct ranges,
inline sequences and sparse input controls.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `row-hash-sum` | 128 | 256 | 2 | 25.20 | 4.38 | 25.99 | 25.27 | 2.02 |
| `col-hash-sum` | 128 | 256 | 2 | 27.22 | 6.41 | 26.41 | 23.38 | 3.50 |
| `row-hash-sum-away` | 128 | 256 | 1 | 26.06 | 6.46 | 16.35 | 15.89 | 2.53 |
| `col-hash-sum-away` | 128 | 256 | 1 | 25.02 | 6.56 | 14.95 | 15.51 | 5.09 |
| `row-hash-first` | 128 | 256 | 2 | 11.40 | 4.26 | 10.27 | – | 1.65 |
| `row-hash-first-away` | 128 | 256 | 1 | 11.12 | 5.84 | 1.43 | – | 2.12 |
| `row-live-sum` | 128 | 256 | 2 | 30.86 | 5.62 | 27.76 | – | 8.62 |
| `row-live-sum-away` | 128 | 256 | 2 | 29.57 | 7.57 | 31.60 | – | 8.42 |
| `row-hash-detached` | 128 | 512 | 2 | 19.38 | 5.79 | 19.51 | – | 1.75 |
| `row-hash-detached-away` | 128 | 512 | 1 | 21.90 | 7.07 | 0.21 | – | 1.65 |
| `row-hash-detached-cells` | 128 | 512 | 128 | 23.01 | 6.76 | 1.14 | – | 1.09 |

## Where to investigate

* [Invalidation areas](../../crates/calc-engine/src/recalc.rs#L5023)
  include the rectangle from a dynamic formula to the bottom right of
  its sheet, even when its current output is a single cell.
* [Spill tracking](../../crates/calc-engine/src/recalc.rs#L11285)
  adds the [non-anchor cells](../../crates/calc-engine/src/spill.rs#L237)
  of a spill as dynamic prerequisites. One cell alone adds no such area.
* [The invalidation walk](../../crates/calc-engine/src/recalc.rs#L5067)
  considers whether a prerequisite could read a blank in that rectangle.
  The two-cell C3 spill watches D3. That cell falls in D2's potential
  rectangle, and C3's own potential rectangle then includes the spill
  below it. This explains the observed boundaries and counts. The
  benchmarks measure publication counts and elapsed time. They do
  not trace individual internal visits.

## Verification and reproduction

The 744 paired trials covered 248 distinct shape and size combinations. Four-worker replays added
57 DNA trials. All regenerated fixture hashes matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. Excel checked the cell after the
results was blank. DNA checked the saved values on reopening and after
recalculation. First and full publication counts matched the formula
anchor counts. No navigation was timed.

* Windows checkout `6c414addf` used the optimized native perf build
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
  and edit times. DNA process peak private memory reached 346.2 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for the paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-LineScanBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -LineScan -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/lines-$Id"
}
Invoke-LineScanBatch grid '4' '1,2,128,4096,65536' 'probe-dyn-across,probe-dyn-left,probe-dyn-away,probe-one-across,probe-plain-across,probe-cse-across' 1
Invoke-LineScanBatch long '4' '262144' 'probe-dyn-across,probe-dyn-left,probe-dyn-away,probe-one-across,probe-plain-across,probe-dyn-across-verify,probe-dyn-away-verify' 1
Invoke-LineScanBatch distance '4' '2,32768' 'probe-dyn-above,probe-dyn-below,probe-dyn-diag,probe-dyn-lower,probe-dyn-far,probe-dyn-bottom,probe-dyn-wall,probe-dyn-remote,probe-plain-remote' 1
Invoke-LineScanBatch parallel '4' '1,2,128,2048' 'probe-dyn-across-k4,probe-dyn-across-k16,probe-dyn-across-k64,probe-one-across-k64,probe-plain-across-k64,probe-dyn-away-k64,probe-dyn-above-k64' 1
Invoke-LineScanBatch readers '64,1024' '64,16384' 'probe-dyn-across,probe-dyn-left,probe-plain-across' 1
Invoke-LineScanBatch detached '128' '8,512' 'row-hash-detached,row-hash-detached-away,row-hash-detached-cells,row-hash-anchor,row-hash-corner,row-hash-check,row-hash-check-away,row-range-check,row-range-check-away' 1
Invoke-LineScanBatch lines '16,128' '16,256' 'row-hash-sum,col-hash-sum,row-hash-sum-away,col-hash-sum-away,row-inline-sum,col-inline-sum,row-head-sum,col-head-sum' 1
Invoke-LineScanBatch sources '128' '256' 'row-hash-first,row-hash-first-away,row-range-sum,row-range-sum-away,row-live-sum,row-live-sum-away,row-bounded-sum,row-bounded-sum-away,col-range-sum,col-range-sum-away,col-live-sum,col-live-sum-away,row-hash-sum-array,col-hash-sum-array' 1
Invoke-LineScanBatch edge '4' '7,8,9' 'probe-dyn-above-r8,probe-dyn-lower-x10,probe-one-above-r8,probe-one-lower-x10,probe-plain-above-r8,probe-plain-lower-x10' 1
Invoke-LineScanBatch fixed '4' '4096' 'probe-dyn-above-r4095,probe-dyn-above-r4096,probe-dyn-above-r4097,probe-dyn-lower-x4097,probe-dyn-lower-x4098,probe-dyn-lower-x4099,probe-dyn-above-r4096-verify,probe-dyn-above-r4097-verify,probe-dyn-lower-x4098-verify,probe-dyn-lower-x4099-verify' 1
Invoke-LineScanBatch rowcut '4' '32767,32768,32769' 'probe-dyn-above-r32768,probe-one-above-r32768,probe-plain-above-r32768' 1
Invoke-LineScanBatch sparse '128' '64,4096' 'row-head-sum,col-head-sum,row-tail-sum,col-tail-sum,row-blank-count,col-blank-count,row-head-first,col-head-first,row-head-size,col-head-size' 1
Invoke-LineScanBatch path '4' '2,16384' 'chain-dyn-k1,chain-dyn-k1-s1,chain-dyn-k8,chain-dyn-k8-s1,chain-dyn-k8-s4,chain-dyn-k8-s8,chain-plain-k8,chain-one-k8' 1
Invoke-LineScanBatch tail '4' '65536' 'chain-dyn-k1,chain-dyn-k1-s1,chain-dyn-k32,chain-dyn-k32-s16,chain-dyn-k32-s32,chain-plain-k32,chain-dyn-k32-verify,chain-dyn-k32-s16-verify' 1
Invoke-LineScanBatch steps '4' '1' 'chain-dyn-k2,chain-dyn-k4,chain-dyn-k8,chain-dyn-k16,chain-dyn-k32,chain-dyn-k64,chain-dyn-k64-s63,chain-plain-k64' 1
Invoke-LineScanBatch grid4 '4' '65536' 'probe-dyn-across,probe-dyn-left,probe-dyn-away,probe-one-across,probe-plain-across' 4
Invoke-LineScanBatch parallel4 '4' '2048' 'probe-dyn-across-k64,probe-plain-across-k64,probe-dyn-away-k64' 4
Invoke-LineScanBatch lines4 '128' '256' 'row-hash-sum,col-hash-sum,row-hash-sum-away,col-hash-sum-away' 4
Invoke-LineScanBatch fixed4 '4' '4096' 'probe-dyn-above-r4096,probe-dyn-above-r4097,probe-dyn-lower-x4098,probe-dyn-lower-x4099' 4
Invoke-LineScanBatch tail4 '4' '65536' 'chain-dyn-k32,chain-dyn-k32-s16,chain-plain-k32' 4
```
