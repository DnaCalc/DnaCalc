# Selecting one column can allocate the entire range

DNA took **100.86 ms** to return the first column of a sparse 1,024 × 2,048
range with CHOOSECOLS. Applying TAKE before the same selector brought that
down to **1.24 ms**. The private memory peak after the first calculation
fell from **195.05 to 2.86 MiB**. Excel took 1.21 and 1.06 ms respectively.
The two formulas return the same 1,024 numbers.

[Workbook layout and shapes](README.md#selecting-one-line-from-a-sparse-range) · [All 124 comparisons](slice-6ed568973.csv)

## Hold the spill and populated cells fixed

C1:C1024 contains 1 through 1,024. R starts at C1 and grows to the right
through blank columns. B1 contains `=CHOOSECOLS(R,1)+$A$1`. The edit
changes A1 from 1 to 2 without touching R. Times are in milliseconds.
Peak is DNA private commit in MiB through first calculation. It was about
2.8 MiB immediately beforehand in every row.

| Source columns | DNA full | DNA edit | Peak | DNA TAKE full | Excel full | Excel edit |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 1.89 | 2.14 | 3.59 | 1.19 | 1.11 | 5.15 |
| 128 | 10.04 | 8.64 | 14.71 | 1.27 | 1.50 | 1.90 |
| 256 | 12.69 | 14.04 | 26.73 | 1.38 | 1.13 | 2.63 |
| 512 | 26.36 | 24.64 | 50.76 | 1.26 | 1.06 | 2.20 |
| 1,024 | 57.63 | 59.13 | 98.87 | 1.16 | 1.00 | 2.16 |
| 2,048 | 100.86 | 100.05 | 195.05 | 1.24 | 1.21 | 2.01 |

From 256 to 2,048 columns, 8× more source area took 7.9× as long for
DNA full calculation. The first calculation added about **96 bytes per
source position** to the process peak at the largest size. Reshaping
the same area to 256 × 8,192 cut the output by 75% but still took
100.10 ms and peaked at 194.86 MiB. The edit repeated the cost.

The TAKE column uses `=TAKE(R,,1)+$A$1`. The closer control
`=CHOOSECOLS(TAKE(R,,1),1)+$A$1` preserves both the large source
reference and the selector. Its A1 edit took 1.46 ms at width 2,048.

## Change the direction and discard blanks

At 1,024 × 1,024, selecting the first or last column or row gave these
ranges of DNA medians. The output is always vertical. The compaction
cases use the same data placement but find the line by ignoring blanks.

| Method | Full ms | A1 edit ms | Peak through first calculation, MiB |
| --- | ---: | ---: | ---: |
| CHOOSECOLS or CHOOSEROWS | 48.75–57.63 | 46.98–59.13 | 98.86–98.91 |
| Same selector after TAKE | 1.44–1.67 | 1.63–1.90 | 2.84–2.95 |
| Same selector on just the populated line | 1.30–1.64 | 1.63–1.71 | 2.83–2.93 |
| INDEX | 1.04–1.38 | 1.21–1.47 | 2.82–2.93 |
| DROP | 1.22–1.62 | 1.45–1.83 | 2.82–2.94 |
| FILTER | 2.05–2.38 | 2.00–2.64 | 2.93–2.96 |
| XLOOKUP | 1.21–1.66 | 1.30–1.77 | 2.88–2.95 |
| TOCOL by row | 79.92–84.25 | 83.16–92.89 | 98.95–99.03 |
| TOCOL by column | 104.98–112.96 | 107.75–114.49 | 98.93–99.04 |
| TOROW then TRANSPOSE | 73.56–78.32 | 73.25–75.99 | 98.91–99.02 |

Column order was particularly expensive for TOCOL. At 256 × 8,192,
`TOCOL(R,1,1)` took 189.95 ms for full calculation and 195.26 ms for
the edit. Excel took 1.11 and 2.17 ms. Scanning by row reduced DNA full
calculation to 148.73 ms with essentially the same peak.

## Why the formulas differ

The [selector implementation](../../crates/calc-func/src/catalogue/arrays.rs#L454)
calls [prepared_one](../../crates/calc-func/src/catalogue/arrays.rs#L96)
on the source before applying either selector. For a single range,
[grid_part](../../crates/calc-func/src/catalogue/kit.rs#L575) creates an
entry for **every** position, then fills in the stored cells. The ordinary
[TOCOL and TOROW paths](../../crates/calc-func/src/catalogue/arrays.rs#L1255)
also prepare the source before dropping blanks. In contrast,
[TAKE and DROP](../../crates/calc-func/src/catalogue/arrays.rs#L385) can
narrow a reference first. [FILTER](../../crates/calc-func/src/catalogue/arrays.rs#L319)
allocates the selected size for its result and still has a mask to evaluate.

The measurements support a cost proportional to **source area** in this
sparse case. They do not establish Excel's internal algorithm. Ignoring
blanks requires finding the populated cells. The notable cost is reserving
space for every empty position even when there are only N stored numbers.

## Reproduce

Run in PowerShell 7 from the repository root after the [optimized build](README.md).
Each invocation uses a fresh output directory. The square comparison combines
the first five shapes from the matrix with the other 43 from the edges run.

```powershell
. ./tools/scale-suite/slice.ps1
$main='direct,choose,take,filter,compact'
$other=($SliceVariants | Where-Object {$_ -notin $main.Split(',')}) -join ','
$options=@{Slice=$true; Runs=3; Threads=1; PrivateMiB=768; Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes $main -Length '128,512,1024' -Width '8,128,1024'
& ./tools/scale-suite/run.ps1 @options -Shapes $other -Length 1024 -Width 1024
& ./tools/scale-suite/run.ps1 @options -Shapes 'choose,take,compact,scan,rowpack,choose-row,take-row,lookup,filter' -Length 256 -Width '1024,8192'
& ./tools/scale-suite/run.ps1 @options -Shapes 'choose,choose-row,take,take-row,compact,narrow' -Length 1024 -Width '256,512,2048'
```

Engine revision `6ed568973c4a2aabe8d1299d31c9dbec28f3758d` with the
benchmark memory counters in this change. Windows x64, native `perf`
profile, one requested DNA thread. Harness SHA-256
`2D34D95EAB2FCDD6E4BE528C48659E2EFF37D2A0C5F00756E87A6ADE80B76D80`.
Guarded private Excel 16.0 build 20729 reported 16 calculation threads.
The 372 paired trials used hash-checked copies of the same inputs in
both engines. Each table entry is a median of three trials unless a
range is given.

Workbook generation, open, checks and DNA save are outside the calculation
timers. Each DNA sample starts a new process. The Excel timers include COM
for CalculateFull after a warm-up and for writing A1 in automatic mode.
Compare scaling within each engine. Millisecond differences near the Excel
call overhead are noisy. The [CSV](slice-6ed568973.csv) gives times in
microseconds including full and edit ranges, with memory in bytes. Windows
private commit peaks are cumulative through the indicated point. The first
two readings bracket the first calculation, before checking values. The
final process peaks include saving and reopening. Excel memory was not measured.

All N expected values passed after each calculation and edit, including the
DNA saved cache and reopened recalculation. DNA published one anchor per
timed calculation. Excel also checked the cell below the spill. No navigation
timings or claims beyond the 2,097,152-cell cap are included.
