# Empty columns can make a growing range expensive

[Generator](padded-window.ps1) · [Parameters](README.md#empty-columns-beside-a-growing-range) · [Medians and ranges](padding-877249033.csv)

## One more empty column, far from every formula

In a sheet with formulas only in B and one number in A1, changing the
right edge of a set of **entirely empty** rectangles from column 2,048
to 2,049 changed DNA's first edit from **18.85 to 143.58 ms**.
Excel took 13.87 and 10.40 ms. All results and all dependencies on
populated cells stayed the same.

Put `=$A$1+ROW()` in B1:B1024. Starting in B1025, fill one of the
following formulas down through B2048. Set A1 to 1 before calculation,
then write 2, restore 1 and write 2 again.

```excel
=$A$1+ROW()+ROWS($AMK$1:BZT1)-(ROW()-1024)
=$A$1+ROW()+ROWS($AMK$1:BZU1)-(ROW()-1024)
```

These are fill-down equivalents. The generator writes literal heights
1 through 1,024 in place of `ROW()-1024` and gives each formula its
own coordinates. In both cases the first column of every rectangle is
column 1,025. Moving the wider rectangles to column 4,097 brings the
first edit to 16.46 ms. The narrower rectangles become expensive
if moved **left one column** to 1,024.

All timings are medians of three trials in milliseconds. N is the
number of readers following M seed formulas. DNA first is initial
calculation after import. Edit is the first A1 write after a full
calculation. Dispatch is the part of that edit spent delivering the
change before calculation. Repeat is the third write. DNA uses one
worker unless marked (4). Peak is median DNA process peak private
memory including checks and save.

| Case | N | M | DNA first | DNA full | DNA edit | Dispatch | DNA edit (4) | DNA repeat | Excel edit | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pad-blank-1024-from1024` | 1024 | 1024 | 194.52 | 16.59 | 134.11 | 115.57 | – | 17.08 | 5.26 | 12.7 |
| `pad-blank-1024-from1025` | 1024 | 1024 | 68.42 | 18.18 | 18.85 | 1.87 | 10.30 | 17.78 | 13.87 | 12.6 |
| `pad-blank-1025-from1025` | 1024 | 1024 | 175.55 | 17.20 | 143.58 | 125.32 | 112.12 | 20.87 | 10.40 | 12.6 |
| `pad-blank-1025-from4096` | 1024 | 1024 | 195.15 | 18.85 | 149.25 | 131.46 | – | 18.68 | 9.77 | 12.6 |
| `pad-blank-1025-from4097` | 1024 | 1024 | 63.26 | 17.78 | 16.46 | 1.69 | 16.61 | 17.32 | 7.46 | 12.3 |
| `pad-blank-1024-from1025` | 512 | 512 | 29.05 | 8.59 | 7.83 | 0.88 | 7.98 | 7.63 | 8.60 | 7.8 |
| `pad-blank-1023-from1025` | 512 | 512 | 22.07 | 6.68 | 6.96 | 0.91 | – | 7.54 | 7.59 | 7.5 |
| `pad-blank-1025-from1025` | 512 | 512 | 59.19 | 9.81 | 37.35 | 29.50 | 37.83 | 10.33 | 9.38 | 7.6 |
| `pad-blank-1026-from1025` | 512 | 512 | 80.15 | 10.23 | 56.45 | 41.45 | – | 9.42 | 4.02 | 7.6 |
| `pad-blank-255-from257` | 256 | 256 | 20.59 | 5.47 | 5.67 | 0.85 | – | 4.61 | 4.59 | 5.4 |
| `pad-blank-256-from256` | 256 | 256 | 23.96 | 4.54 | 11.28 | 4.64 | – | 4.83 | 3.82 | 5.4 |
| `pad-blank-256-from257` | 256 | 256 | 17.53 | 4.55 | 5.58 | 0.81 | – | 4.89 | 3.96 | 5.5 |
| `pad-blank-257-from257` | 256 | 256 | 23.16 | 4.79 | 10.44 | 5.64 | – | 5.47 | 4.61 | 5.4 |
| `pad-blank-257-from1025` | 256 | 256 | 21.74 | 3.93 | 4.76 | 0.64 | – | 6.29 | 6.00 | 5.5 |

The `near` batch checks adjacent positions and widths around the
1,024-column boundary. The `small` batch repeats the experiment one
level down at 256 columns. The CSV includes open, full calculation,
all three edits, dispatch, ranges of samples and worker settings.

## Making the range taller can make the edit cheaper

With 2,048 readers following 2,048 seeds, the first blank rectangle
is C1:BZV1 and the last is C1:BZV2048. Appending 2,048 **empty rows**
to every rectangle changes the first edit from
**925.31 and 44.12 ms** (original and extended). Dispatch alone drops from
891.24 to 4.97 ms.
The repeat edits took 37.49 and 39.76 ms. Excel's first edits took
6.20 and 6.83 ms.

| Case | N | M | DNA first | DNA full | DNA edit | Dispatch | DNA edit (4) | DNA repeat | Excel edit | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pad-blank-2048` | 256 | 256 | 25.71 | 5.02 | 11.53 | 6.60 | – | 4.50 | 5.63 | 5.4 |
| `pad-blank-2048-extra2048` | 256 | 256 | 19.57 | 4.74 | 5.53 | 1.08 | – | 3.38 | 10.27 | 5.4 |
| `pad-blank-2048` | 512 | 512 | 50.99 | 6.32 | 31.57 | 25.89 | – | 5.83 | 3.65 | 7.7 |
| `pad-blank-2048-extra2048` | 512 | 512 | 30.04 | 6.07 | 7.91 | 1.22 | – | 7.51 | 9.49 | 7.6 |
| `pad-blank-2048` | 64 | 1024 | 20.20 | 8.45 | 13.88 | 6.87 | – | 8.60 | 6.10 | 6.4 |
| `pad-blank-2048` | 256 | 1024 | 52.95 | 9.05 | 37.54 | 27.28 | – | 12.13 | 2.86 | 7.6 |
| `pad-blank-2048` | 1024 | 1024 | 219.66 | 17.21 | 143.43 | 124.50 | 129.13 | 29.69 | 12.28 | 12.2 |
| `pad-blank-2048-extra2048` | 64 | 1024 | 14.39 | 7.43 | 8.48 | 1.46 | – | 8.49 | 5.19 | 6.6 |
| `pad-blank-2048-extra2048` | 256 | 1024 | 29.47 | 10.62 | 12.48 | 1.77 | – | 13.73 | 3.90 | 7.5 |
| `pad-blank-2048-extra2048` | 1024 | 1024 | 85.94 | 20.45 | 21.55 | 2.76 | 15.18 | 20.00 | 4.12 | 12.5 |
| `pad-rows-1` | 2048 | 2048 | 138.06 | 34.83 | 43.06 | 7.19 | 20.94 | 41.09 | 13.56 | 21.7 |
| `pad-rows-2048` | 2048 | 2048 | 1485.56 | 35.05 | 1043.11 | 1004.21 | 777.54 | 40.61 | 16.72 | 111.5 |
| `pad-rows-2048-fixed` | 2048 | 2048 | 175.32 | 34.36 | 41.51 | 3.75 | – | 44.19 | 8.59 | 21.2 |
| `pad-blank-2048` | 2048 | 2048 | 948.57 | 39.32 | 925.31 | 891.24 | 669.68 | 37.49 | 6.20 | 21.0 |
| `pad-blank-2048-extra2048` | 2048 | 2048 | 154.96 | 45.28 | 44.12 | 4.97 | 19.75 | 39.76 | 6.83 | 21.1 |

At fixed width 2,048, doubling both formula counts from 1,024 to
2,048 multiplied first-edit dispatch for the empty ranges by
7.2×. With the additional rows the factor was
1.8×. The fixed-width `span` batch also varies
the reader count independently. Timings were variable, so these
ratios describe this sweep only.

### Extending the bottom edge versus shifting the entire rectangle

| Case | N | M | DNA first | DNA full | DNA edit | Dispatch | DNA edit (4) | DNA repeat | Excel edit | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pad-blank-1024` | 1024 | 1024 | 200.35 | 17.79 | 139.76 | 121.34 | – | 21.13 | 5.53 | 12.6 |
| `pad-blank-1024-extra256` | 1024 | 1024 | 203.88 | 19.34 | 136.67 | 118.19 | – | 17.98 | 8.37 | 12.5 |
| `pad-blank-1024-extra512` | 1024 | 1024 | 141.01 | 18.18 | 93.83 | 75.89 | – | 24.48 | 4.08 | 12.6 |
| `pad-blank-1024-extra768` | 1024 | 1024 | 95.69 | 20.39 | 46.24 | 28.94 | – | 17.29 | 7.06 | 12.5 |
| `pad-blank-1024-extra1023` | 1024 | 1024 | 73.33 | 17.96 | 20.31 | 2.61 | – | 18.28 | 6.40 | 12.4 |
| `pad-blank-1024-extra1024` | 1024 | 1024 | 72.06 | 22.47 | 20.97 | 2.53 | – | 17.07 | 7.09 | 12.5 |
| `pad-blank-1024-down1024` | 1024 | 1024 | 219.98 | 19.83 | 189.17 | 171.69 | – | 19.02 | 8.22 | 12.4 |
| `pad-blank-1024-down2048` | 1024 | 1024 | 73.81 | 20.68 | 21.77 | 1.81 | – | 19.36 | 4.37 | 12.8 |
| `pad-blank-1024-down1536` | 1024 | 1024 | 134.34 | 17.83 | 85.57 | 68.55 | – | 19.17 | 3.60 | 12.7 |
| `pad-blank-1024-down1792` | 1024 | 1024 | 132.27 | 19.14 | 57.63 | 39.99 | – | 18.02 | 8.68 | 12.8 |
| `pad-blank-1024-down2047` | 1024 | 1024 | 75.69 | 19.63 | 20.74 | 2.16 | – | 17.28 | 5.11 | 12.8 |
| `pad-blank-1024-down2049` | 1024 | 1024 | 70.79 | 18.23 | 19.78 | 1.83 | – | 19.07 | 5.93 | 12.3 |

Adding 1,023 rows makes even the shortest rectangle at least as tall
as it is wide. Moving it down preserves the width-to-height ratio.
Moving down 1,024 rows leaves overlap with the rows of the readers
but none with the seeds. Moving down 2,048 rows puts every rectangle
below all formulas.

## Empty columns beside real precedents

For `pad-rows`, each rectangle starts in column B. The unpadded
version reads only the seeds and the wider version appends empty
columns. All seed cells referenced by each reader remain identical.
At 2,048 readers, widening from one column to 2,048 increased DNA
peak private memory from 21.7 to 111.5 MiB.
The all-blank version used 21.0 MiB. The memory increase therefore
depends on which cells are inside the range. The time increase occurs
even with no populated cells inside.

| Case | N | M | DNA first | DNA full | DNA edit | Dispatch | DNA edit (4) | DNA repeat | Excel edit | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pad-rows-2` | 1024 | 1024 | 73.28 | 20.53 | 23.48 | 3.98 | – | 26.68 | 10.09 | 12.8 |
| `pad-rows-256` | 1024 | 1024 | 96.21 | 19.85 | 30.70 | 10.32 | – | 20.88 | 10.20 | 14.2 |
| `pad-rows-512` | 1024 | 1024 | 157.70 | 17.85 | 78.04 | 56.80 | – | 19.97 | 12.56 | 17.3 |
| `pad-rows-768` | 1024 | 1024 | 263.40 | 16.92 | 119.36 | 98.24 | – | 18.87 | 8.32 | 23.0 |
| `pad-rows-1024` | 1024 | 1024 | 298.85 | 16.85 | 161.41 | 145.84 | – | 18.17 | 13.42 | 33.1 |
| `pad-rows-1025` | 1024 | 1024 | 239.67 | 23.65 | 168.67 | 148.93 | – | 21.18 | 7.04 | 33.0 |
| `pad-rows-1536` | 1024 | 1024 | 278.18 | 17.45 | 159.00 | 143.02 | – | 20.10 | 8.06 | 33.1 |
| `pad-skip-1` | 1024 | 1024 | 70.69 | 13.99 | 17.08 | 2.45 | – | 16.29 | 6.78 | 13.0 |
| `pad-skip-1024` | 1024 | 1024 | 290.10 | 15.60 | 155.36 | 140.85 | – | 16.16 | 8.25 | 33.3 |
| `pad-first-1` | 1024 | 1024 | 77.07 | 18.92 | 19.20 | 3.15 | – | 16.03 | 18.16 | 12.1 |
| `pad-first-1024` | 1024 | 1024 | 268.03 | 16.44 | 135.80 | 120.75 | – | 12.67 | 7.76 | 32.7 |
| `pad-last-1` | 1024 | 1024 | 50.61 | 10.97 | 14.64 | 1.96 | – | 11.68 | 7.66 | 12.1 |
| `pad-last-1024` | 1024 | 1024 | 308.11 | 16.25 | 118.84 | 105.11 | – | 11.58 | 6.89 | 32.7 |
| `pad-split-1024` | 1024 | 1024 | 137.34 | 11.80 | 104.80 | 89.60 | – | 13.46 | 7.43 | 13.3 |

The same effect occurs with INDEX of the first or last seed and even
with SUM in an IF branch that never runs. The `methods` batch also
reverses reader order and holds the bottom edge fixed. The `fixed`
batch varies the number of seeds independently with 512 readers.

## Where to look

The [reverse dependency index](../../crates/calc-engine/src/graph.rs#L333)
uses blocks whose widths begin at four columns and grow by factors
of four. For width 1,024 the rectangle starting in column 1,025 is
in the next block after B. Width 1,025 instead selects blocks 4,096
columns wide, putting B and that same start in one block. That
predicts the changes at columns 1,025 and 4,097. Earlier
[sliding windows](WINDOW.md) showed the four-column boundary.

There is also a direction choice. [Rect::line](../../crates/calc-engine/src/graph.rs#L264)
groups tall rectangles by their common top, left and right sides.
For wide rectangles the group includes the bottom row, which changes
for each reader. [Finding groups for a cell](../../crates/calc-engine/src/graph.rs#L836)
can skip a group together. With many distinct groups it can encounter
a separate candidate for each reader before rejecting a column outside
the rectangle. This is consistent with work approaching a product of
formula and reader counts on the first edit. The tests have no direct
counters for those visits and do not establish a complexity bound.


## Verification and reproduction

The 297 paired trials covered 99 batch settings and
98 distinct shape and size combinations. Four-worker replays added
48 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. DNA checked the saved values on reopening and after
recalculation. All five publication counts matched M + N. No navigation was timed.

* Windows checkout `877249033` used the optimized native perf build
  from `02175f352`.
  Calculation and benchmark sources matched. Changes to the desktop title bar and the host proposal report were outside the measured paths.
  SHA-256 `83C8533657DBD8A441695B1CFA3CA30FC2BBC0EBC9986437D499EB8F508B1A48`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 138.0 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-PaddingBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Window -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/padding-$Id"
}
Invoke-PaddingBatch near '512' '512' 'pad-blank-1024-from1023,pad-blank-1024-from1024,pad-blank-1024-from1025,pad-blank-1024-from1026,pad-blank-1023-from1025,pad-blank-1025-from1025,pad-blank-1026-from1025,pad-blank-1025-from4096,pad-blank-1025-from4097' 1
Invoke-PaddingBatch span '64,256,1024' '1024' 'pad-rows-1,pad-rows-2048,pad-rows-2048-fixed,pad-blank-2048,pad-blank-2048-extra2048' 1
Invoke-PaddingBatch low '256' '256' 'pad-rows-1,pad-rows-2048,pad-blank-2048,pad-blank-2048-extra2048' 1
Invoke-PaddingBatch medium '512' '512' 'pad-rows-1,pad-rows-2048,pad-blank-2048,pad-blank-2048-extra2048' 1
Invoke-PaddingBatch high '2048' '2048' 'pad-rows-1,pad-rows-2048,pad-rows-2048-fixed,pad-blank-2048,pad-blank-2048-extra2048' 1
Invoke-PaddingBatch width '1024' '1024' 'pad-rows-2,pad-rows-64,pad-rows-256,pad-rows-512,pad-rows-768,pad-rows-1023,pad-rows-1024,pad-rows-1025,pad-rows-1536,pad-rows-2049' 1
Invoke-PaddingBatch depth '1024' '1024' 'pad-blank-1024,pad-blank-1024-extra1,pad-blank-1024-extra256,pad-blank-1024-extra512,pad-blank-1024-extra768,pad-blank-1024-extra1023,pad-blank-1024-extra1024,pad-blank-1024-down512,pad-blank-1024-down1024,pad-blank-1024-down2048' 1
Invoke-PaddingBatch methods '1024' '1024' 'pad-skip-1,pad-skip-1024,pad-first-1,pad-first-1024,pad-last-1,pad-last-1024,pad-split-1024,pad-rows-1024-back,pad-rows-1024-end,pad-rows-1024-end-back,pad-first-1024-end,pad-last-1024-end,pad-blank-1024-fixed' 1
Invoke-PaddingBatch fixed '512' '512,1024,2048' 'pad-rows-512,pad-rows-1024,pad-rows-2048,pad-blank-1024,pad-blank-1024-extra1024' 1
Invoke-PaddingBatch small '256' '256' 'pad-blank-255-from257,pad-blank-256-from256,pad-blank-256-from257,pad-blank-257-from257,pad-blank-257-from1025' 1
Invoke-PaddingBatch far '1024' '1024' 'pad-blank-1024-from1024,pad-blank-1024-from1025,pad-blank-1025-from1025,pad-blank-1025-from4096,pad-blank-1025-from4097' 1
Invoke-PaddingBatch shift '1024' '1024' 'pad-blank-1024-down1536,pad-blank-1024-down1792,pad-blank-1024-down2047,pad-blank-1024-down2049' 1
Invoke-PaddingBatch near4 '512' '512' 'pad-blank-1024-from1024,pad-blank-1024-from1025,pad-blank-1025-from1025,pad-blank-1025-from4097' 4
Invoke-PaddingBatch span4 '1024' '1024' 'pad-rows-1,pad-rows-2048,pad-rows-2048-fixed,pad-blank-2048,pad-blank-2048-extra2048' 4
Invoke-PaddingBatch high4 '2048' '2048' 'pad-rows-1,pad-rows-2048,pad-blank-2048,pad-blank-2048-extra2048' 4
Invoke-PaddingBatch far4 '1024' '1024' 'pad-blank-1024-from1025,pad-blank-1025-from1025,pad-blank-1025-from4097' 4
```
