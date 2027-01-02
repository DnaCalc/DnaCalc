# One character changes the cost of joining text in a spill

Move one q from C2 to C1, across a run of empty strings.
The **formula and final text stay identical**. DNA full calculation
rose from **7.68 to 18.80 ms**.
The three samples spanned 5.57–10.11 and 16.28–47.83 ms,
respectively. Excel took 12.03 and
11.91 ms on the same workbooks.
The step follows the length of an intermediate string near 8,184
UTF-16 units. The cases below separate this local effect from the
general cost of copying a growing prefix.

[Generator](join-text.ps1) · [Parameters](README.md#concatenating-text-with-ampersands) ·
[Measurements and ranges](join-14a46e444.csv)

## A fixed-length result

E1 through E8 contain 1 through 8. Add A1, initially 1, to get eight
IDs. Join each ID to C1, then to 510 literal empty strings, then to C2.
C1 and C2 together hold 8,192 copies of q. D1 holds all 8,192 in one
cell. Here is the formula in B1 shortened to two empty strings.

```excel
=((E1:E8+$A$1)&$C$1&""&""&$C$2=((E1:E8+$A$1)&$D$1))*(E1:E8+$A$1)
```

The actual 512-piece cases are `join-front-vector-k512-tail9` and
`join-front-vector-k512-tail8`. With nine letters in C2, each empty
append receives 8,183 letters plus a one-digit ID. With eight in C2,
it receives 8,184 letters plus the digit. All eight results still
compare equal to the independent construction on the right.

Times are medians of three trials in milliseconds. DNA uses one worker
unless marked (4). Repeat is the final A1 edit in 1 → 2 → 1 → 2.
A dash means no replay. N counts outputs, M counts letters excluding
the ID, and K counts pieces after the ID.

| N | K | Tail | C1 | ID digits | DNA full | Excel full | DNA repeat | Excel repeat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 512 | 10 | 8182 | 1 | 6.32 | 13.92 | 5.58 | 13.06 |
| 8 | 512 | 9 | 8183 | 1 | 7.68 | 12.03 | 5.70 | 9.87 |
| 8 | 512 | 8 | 8184 | 1 | 18.80 | 11.91 | 14.97 | 10.38 |
| 8 | 512 | 7 | 8185 | 1 | 21.15 | 11.35 | 11.70 | 10.19 |
| 64 | 128 | 11 | 8181 | 2 | 30.87 | 24.41 | 20.73 | 25.08 |
| 64 | 128 | 10 | 8182 | 2 | 43.55 | 22.82 | 37.22 | 23.54 |
| 64 | 128 | 9 | 8183 | 2 | 87.93 | 26.99 | 77.38 | 24.05 |
| 64 | 128 | 8 | 8184 | 2 | 82.77 | 24.05 | 58.18 | 23.91 |
| 256 | 64 | 12 | 8180 | 3 | 85.83 | 56.23 | 84.51 | 58.70 |
| 256 | 64 | 11 | 8181 | 3 | 94.12 | 58.18 | 82.43 | 53.96 |
| 256 | 64 | 10 | 8182 | 3 | 149.78 | 54.21 | 139.43 | 53.65 |
| 256 | 64 | 9 | 8183 | 3 | 183.97 | 51.61 | 181.16 | 51.53 |

The digits column gives the longest ID on full calculation. At N = 64
the two-digit IDs cross from 8,184 to 8,185 units as the tail goes from
10 to 9. At N = 256 the three-digit IDs cross between tails 11 and 10.
These are separate within-size comparisons. Shorter IDs in the same
spill can remain below the step. On the repeat edit the eight-row
case includes one two-digit ID.

### Removing the tail and reversing the sweep

The pin batch appends 511 empty strings to the ID and C1. Here M is
the length of C1. The retrace batch descends through the same region
and includes individual cell formulas. The two sets of vector rows
below are separate captures.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `join-front-vector-k512-empty` | 8 | 8183 | 6.88 | 10.93 | 6.30 | – | 9.85 |
| `join-front-vector-k512-empty` | 8 | 8184 | 30.11 | 10.75 | 17.49 | – | 10.80 |
| `join-front-vector-k512-empty` | 8 | 8184 | 28.26 | 11.46 | 9.76 | – | 8.79 |
| `join-front-cells-k512-empty` | 8 | 8184 | 4.16 | 7.59 | 4.64 | – | 9.40 |
| `join-front-vector-k512-empty` | 8 | 8183 | 5.08 | 11.06 | 4.87 | – | 10.81 |
| `join-front-cells-k512-empty` | 8 | 8183 | 4.16 | 7.97 | 4.08 | – | 8.74 |
| `join-front-cells-k128-tail9` | 64 | 8192 | 12.19 | 15.49 | 12.94 | 10.38 | 14.46 |
| `join-front-cells-k128-tail10` | 64 | 8192 | 7.94 | 15.37 | 8.60 | 8.06 | 15.40 |
| `join-front-vector-k128-once-tail9` | 64 | 8192 | 2.04 | 2.66 | 2.29 | – | 4.36 |
| `join-front-vector-k128-once-tail10` | 64 | 8192 | 2.48 | 2.76 | 2.09 | – | 2.76 |

The [text operator](../../crates/calc-func/src/catalogue/text.rs#L62)
allocates space for both operands and copies both slices even when
one is empty. The [array evaluation loop](../../crates/calc-fml/src/eval/run.rs#L3119)
visits each position. These paths explain the repeated work. The
measurements do not identify which allocation or copying cost changes
near this particular length. Treat the boundary as an observation on
this Windows build.

## Ordinary nonempty pieces

Now each short piece is a single q. Move the long one along the
expression without changing the number of joins, references or letters.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `join-front-vector-k128` | 32 | 32765 | 164.30 | 50.47 | 113.08 | – | 43.74 |
| `join-at32-vector-k128` | 32 | 32765 | 144.10 | 40.57 | 86.02 | – | 34.37 |
| `join-at64-vector-k128` | 32 | 32765 | 101.60 | 28.41 | 70.87 | – | 25.47 |
| `join-at96-vector-k128` | 32 | 32765 | 45.31 | 14.77 | 48.15 | – | 14.06 |
| `join-at127-vector-k128` | 32 | 32765 | 6.99 | 3.90 | 6.61 | – | 3.46 |
| `join-last-vector-k128` | 32 | 32765 | 4.78 | 2.83 | 5.18 | – | 3.10 |
| `join-front-cells-k128` | 32 | 32765 | 69.65 | 29.52 | 67.60 | – | 30.56 |
| `join-last-cells-k128` | 32 | 32765 | 5.78 | 1.63 | 5.93 | – | 1.47 |

In a left-to-right join the long piece is copied at every step after it
enters the expression. Placing it last avoids those extra copies.
The front case processes roughly N × K × M units when M is much
larger than K. Endpoint timings alone cannot distinguish the cost of
the joins from the shared comparison, ID conversion and publication.

## Changing just the parentheses

For the same N = 32 and M = 16,384, group the 256 pieces before
joining them to the ID array. Group G puts parentheses around each
run of G scalar pieces. Once puts a single pair around the whole
suffix. Tree pairs neighboring terms starting with the ID.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `join-front-vector-k256` | 32 | 16384 | 108.80 | 38.88 | 79.46 | – | 36.93 |
| `join-front-vector-k256-group2` | 32 | 16384 | 107.24 | 21.57 | 57.23 | – | 22.20 |
| `join-front-vector-k256-group8` | 32 | 16384 | 25.25 | 7.23 | 22.31 | – | 7.52 |
| `join-front-vector-k256-group32` | 32 | 16384 | 8.61 | 3.10 | 8.89 | – | 2.59 |
| `join-front-vector-k256-group128` | 32 | 16384 | 6.05 | 2.54 | 5.04 | – | 3.75 |
| `join-front-vector-k256-once` | 32 | 16384 | 9.49 | 3.22 | 6.47 | – | 3.01 |
| `join-front-vector-k256-tree` | 32 | 16384 | 6.67 | 2.97 | 7.94 | – | 3.24 |

### Growing the expression at eight letters per piece

Each of the 64 results contains K equal pieces. The ordinary join
copies 8 × (1 + 2 + … + K) suffix characters per ID. That component
is quadratic in K. A balanced tree limits how often each letter is
copied. Grouping the suffix once can still do quadratic work on one
scalar, but only the final join requires the full ID vector. These
are work counts for the expressions, not fitted timing exponents.
The table shows repeat edits.

| K | M | DNA cells | DNA spill | DNA spill tree | DNA spill once | Excel cells | Excel spill | Excel spill tree | Excel spill once |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 16 | 128 | 1.27 | 1.05 | 0.93 | 0.86 | 1.09 | 1.21 | 1.04 | 1.07 |
| 32 | 256 | 1.53 | 1.49 | 0.69 | 0.62 | 1.46 | 2.05 | 1.27 | 1.50 |
| 64 | 512 | 2.69 | 2.65 | 1.10 | 0.60 | 1.23 | 2.29 | 1.63 | 0.99 |
| 128 | 1024 | 5.62 | 7.79 | 1.29 | 0.82 | 1.27 | 2.81 | 1.35 | 1.20 |
| 256 | 2048 | 13.18 | 12.14 | 1.64 | 1.11 | 1.75 | 6.55 | 1.43 | 1.48 |
| 512 | 4096 | 32.47 | 25.53 | 2.33 | 1.83 | 14.94 | 22.77 | 2.15 | 2.22 |

## Many rows and worker count

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `join-front-cells-k64` | 128 | 16384 | 19.79 | 30.69 | 18.42 | 15.45 | 31.07 |
| `join-last-cells-k64` | 128 | 16384 | 4.31 | 1.55 | 4.30 | 4.76 | 1.53 |
| `join-front-vector-k64` | 128 | 16384 | 193.74 | 57.31 | 179.57 | 181.39 | 54.74 |
| `join-last-vector-k64` | 128 | 16384 | 8.90 | 6.30 | 10.06 | 9.21 | 5.66 |
| `join-front-vector-k64-once` | 128 | 16384 | 7.23 | 5.33 | 7.65 | 7.46 | 4.91 |
| `join-front-vector-k64-tree` | 128 | 16384 | 25.28 | 10.54 | 26.03 | 23.52 | 9.27 |
| `join-front-vector-k32` | 4096 | 512 | 167.47 | 33.22 | 181.58 | 155.42 | 33.01 |
| `join-front-vector-k32-once` | 4096 | 512 | 23.30 | 6.61 | 23.29 | 27.04 | 7.04 |
| `join-front-vector-k32-tree` | 4096 | 512 | 46.44 | 14.63 | 46.67 | 46.93 | 13.42 |
| `join-front-cells-k32` | 4096 | 512 | 75.75 | 2.74 | 76.36 | 35.49 | 4.13 |

At 128 rows, switching from 128 ordinary formulas to one spill
increased the repeat edit from 18.42 to 179.57 ms in DNA and from
31.07 to 54.74 ms in Excel. Four DNA workers left the spill at
181.39 ms. A single pair of parentheses around the shared suffix
brought the one-worker spill down to 7.65 ms, with Excel at 4.91 ms.

All cases use ordinary worksheet text comparison to check the constructed
strings. Every returned numeric ID is checked exactly. This does not test
case-sensitive string comparison or different Unicode representations.


## Verification and reproduction

The 1047 paired trials covered 349 batch settings and
339 distinct shape and size combinations. Four-worker replays added
111 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. DNA checked the saved values on reopening and after
recalculation. All five DNA publication counts matched N for scalar formulas and one for spills. Excel checked the next B cell was blank. No navigation was timed.

* Windows checkout `14a46e444` used the optimized native perf build
  from `14a46e444`.
  The benchmark was rebuilt on this revision.
  SHA-256 `7987AA23EEA294CE04AA3C76F1BEA4656ADC9B60D499A3383212C2E20DE5BB34`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 32.7 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-JoinBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Extract -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/join-$Id"
}
Invoke-JoinBatch grid '8,32,128' '128,2048,16384' 'join-front-cells-k64,join-last-cells-k64,join-front-vector-k64,join-last-vector-k64,join-front-vector-k64-once,join-front-vector-k64-tree' 1
Invoke-JoinBatch size '16,64' '512,8192' 'join-front-cells-k256,join-last-cells-k256,join-even-cells-k256,join-front-vector-k256,join-last-vector-k256,join-even-vector-k256,join-even-vector-k256-tree,join-even-cells-k256-tree,join-front-vector-k256-once' 1
Invoke-JoinBatch pos '32' '32765' 'join-front-vector-k128,join-at2-vector-k128,join-at16-vector-k128,join-at32-vector-k128,join-at64-vector-k128,join-at96-vector-k128,join-at127-vector-k128,join-last-vector-k128,join-front-cells-k128,join-at64-cells-k128,join-last-cells-k128' 1
Invoke-JoinBatch group '32' '16384' 'join-front-vector-k256,join-front-vector-k256-group2,join-front-vector-k256-group4,join-front-vector-k256-group8,join-front-vector-k256-group16,join-front-vector-k256-group32,join-front-vector-k256-group64,join-front-vector-k256-group128,join-front-vector-k256-once,join-front-vector-k256-tree,join-front-cells-k256-group16,join-front-cells-k256-once,join-front-cells-k256-tree' 1
Invoke-JoinBatch blank '32' '1,32765' 'join-front-vector-k128-empty,join-last-vector-k128-empty,join-front-cells-k128-empty,join-last-cells-k128-empty,join-front-vector-k128-tree-empty,join-front-vector-k128-once-empty,join-front-cells-k128-once-empty' 1
Invoke-JoinBatch unit '16' '16384' 'join-front-vector-k1,join-front-cells-k1,join-front-vector-k4,join-front-cells-k4,join-front-vector-k16,join-front-cells-k16,join-front-vector-k64,join-front-cells-k64,join-front-vector-k256,join-front-cells-k256,join-front-vector-k512,join-front-cells-k512' 1
Invoke-JoinBatch count '256,1024,4096' '512' 'join-front-vector-k32,join-last-vector-k32,join-front-vector-k32-once,join-front-vector-k32-tree,join-front-cells-k32,join-last-cells-k32' 1
Invoke-JoinBatch scale16 '64' '128' 'join-even-cells-k16,join-even-cells-k16-tree,join-even-vector-k16,join-even-vector-k16-tree,join-even-vector-k16-once' 1
Invoke-JoinBatch scale32 '64' '256' 'join-even-cells-k32,join-even-cells-k32-tree,join-even-vector-k32,join-even-vector-k32-tree,join-even-vector-k32-once' 1
Invoke-JoinBatch scale64 '64' '512' 'join-even-cells-k64,join-even-cells-k64-tree,join-even-vector-k64,join-even-vector-k64-tree,join-even-vector-k64-once' 1
Invoke-JoinBatch scale128 '64' '1024' 'join-even-cells-k128,join-even-cells-k128-tree,join-even-vector-k128,join-even-vector-k128-tree,join-even-vector-k128-once' 1
Invoke-JoinBatch scale256 '64' '2048' 'join-even-cells-k256,join-even-cells-k256-tree,join-even-vector-k256,join-even-vector-k256-tree,join-even-vector-k256-once' 1
Invoke-JoinBatch scale512 '64' '4096' 'join-even-cells-k512,join-even-cells-k512-tree,join-even-vector-k512,join-even-vector-k512-tree,join-even-vector-k512-once' 1
Invoke-JoinBatch band '64' '4096,6144,7936,8192,8448,10240,12288,14336,16128,16384,16640,20480,24576,32765' 'join-front-vector-k64,join-front-cells-k64,join-last-vector-k64' 1
Invoke-JoinBatch ratio '8,128' '7936,8448,12288,16128' 'join-front-vector-k64,join-front-cells-k64' 1
Invoke-JoinBatch edge '64' '8000,8128,8152,8160,8168,8176,8180,8184,8188,8191,8192,8193,8200,8224' 'join-front-vector-k128-empty,join-front-cells-k128-empty' 1
Invoke-JoinBatch rise '64' '8128,8160,8176,8208,8224,8240,8256,8288' 'join-front-vector-k64' 1
Invoke-JoinBatch pin '8' '8177,8178,8179,8180,8181,8182,8183,8184,8185,8186,8187,8188,8189,8190,8191,8192' 'join-front-vector-k512-empty' 1
Invoke-JoinBatch narrow '64' '8192,8191,8190,8189,8188,8187,8186,8185,8184,8183,8182,8181,8180,8179,8178,8177' 'join-front-vector-k128-empty' 1
Invoke-JoinBatch single '8' '8192' 'join-front-vector-k512-tail10,join-front-vector-k512-tail9,join-front-vector-k512-tail8,join-front-vector-k512-tail7,join-front-cells-k512-tail10,join-front-cells-k512-tail9,join-front-cells-k512-tail8,join-front-cells-k512-tail7,join-front-vector-k512-empty' 1
Invoke-JoinBatch double '64' '8192' 'join-front-vector-k128-tail7,join-front-vector-k128-tail8,join-front-vector-k128-tail9,join-front-vector-k128-tail10,join-front-vector-k128-tail11,join-front-cells-k128-tail9,join-front-cells-k128-tail10,join-front-vector-k128-once-tail9,join-front-vector-k128-once-tail10' 1
Invoke-JoinBatch triple '256' '8192' 'join-front-vector-k64-tail8,join-front-vector-k64-tail9,join-front-vector-k64-tail10,join-front-vector-k64-tail11,join-front-vector-k64-tail12,join-front-cells-k64-tail10,join-front-cells-k64-tail11,join-front-vector-k64-once-tail10,join-front-vector-k64-once-tail11' 1
Invoke-JoinBatch retrace '8' '8185,8184,8183,8182' 'join-front-vector-k512-empty,join-front-cells-k512-empty' 1
Invoke-JoinBatch grid4 '128' '16384' 'join-front-cells-k64,join-last-cells-k64,join-front-vector-k64,join-last-vector-k64,join-front-vector-k64-once,join-front-vector-k64-tree' 4
Invoke-JoinBatch size4 '64' '8192' 'join-front-cells-k256,join-last-cells-k256,join-even-cells-k256,join-front-vector-k256,join-last-vector-k256,join-even-vector-k256,join-even-vector-k256-tree,join-even-cells-k256-tree,join-front-vector-k256-once' 4
Invoke-JoinBatch blank4 '32' '32765' 'join-front-vector-k128-empty,join-last-vector-k128-empty,join-front-cells-k128-empty,join-last-cells-k128-empty,join-front-vector-k128-tree-empty,join-front-vector-k128-once-empty,join-front-cells-k128-once-empty' 4
Invoke-JoinBatch count4 '4096' '512' 'join-front-vector-k32,join-last-vector-k32,join-front-vector-k32-once,join-front-vector-k32-tree,join-front-cells-k32,join-last-cells-k32' 4
Invoke-JoinBatch scale5124 '64' '4096' 'join-even-cells-k512,join-even-cells-k512-tree,join-even-vector-k512,join-even-vector-k512-tree,join-even-vector-k512-once' 4
Invoke-JoinBatch double4 '64' '8192' 'join-front-vector-k128-tail9,join-front-vector-k128-tail10,join-front-cells-k128-tail9,join-front-cells-k128-tail10' 4
```
