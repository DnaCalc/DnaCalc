# Moving one value breaks reuse across 512 SUM formulas

A range contains 4,032 ones and 64 blanks. Move the 1 in C97 to C65,
leaving C97 empty. This splits the blanks into **33 runs instead of 32**.
DNA's median full calculation for 512 readers went from **9.37 to 410.87 ms**.
Excel took 2.50 and 2.68 ms. The numbers, range size and reader formulas
are identical. Each workbook carries the same pattern in A for the
source-edit control.

[Workbook layouts](README.md#changing-the-arrangement-of-blanks) · [115 configurations and 345 paired trials](gaps-448c1aee7.csv)

## A sharp change at 33 runs

Each B cell computes `SUM($C$1:$C$4096)-4032+$A$1+ROW()`. The edit
changes A1 from 1 to 2 without changing C. Times are in milliseconds.

| Blank runs | 1 | 16 | 30 | 31 | 32 | 33 | 34 | 35 | 64 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| DNA full | 4.57 | 6.11 | 7.51 | 7.34 | 9.37 | 410.87 | 342.62 | 337.80 | 347.22 |
| DNA edit | 5.34 | 6.86 | 8.34 | 7.76 | 9.84 | 443.15 | 335.66 | 336.67 | 353.61 |
| Excel full | 3.10 | 2.95 | 3.01 | 2.89 | 2.50 | 2.68 | 2.52 | 2.71 | 3.14 |

Across three full calculations, the slowest 32-run trial was 9.85 ms.
The fastest 33-run trial was 340.14 ms. At 33 runs the time grew roughly
with readers × range length over the measured sizes. At 32 runs, changing
only the length had a much smaller effect.

| Readers | Range length | DNA full, 32 runs | DNA full, 33 runs |
| ---: | ---: | ---: | ---: |
| 32 | 4,096 | 1.32 | 24.04 |
| 128 | 4,096 | 4.57 | 103.99 |
| 512 | 4,096 | 9.37 | 410.87 |
| 512 | 1,024 | 8.45 | 96.74 |
| 512 | 256 | 8.29 | 33.47 |

The effect persisted with 512 readers of 4,096 cells in one **row**
(7.54 to 332.24 ms), in a 16-column rectangle (7.81 to 325.95 ms)
and with blanks near the end (7.46 to 360.01 ms). Editing a number
**inside** the summed range took 8.26 versus 340.97 ms. Requesting four
DNA threads still gave 8.67 versus 338.08 ms for the original full
calculation. Replacing the blanks with zeros gave 3.62 ms in both layouts.

At 256 readers of 4,096 cells, AVERAGE rose from 4.82 to 170.08 ms,
COUNTIF from 10.04 to 64.35 ms, MEDIAN from 17.90 to 54.21 ms and MAX
from 16.71 to 55.53 ms. SUMIF was expensive on both sides at 164.66 and
228.78 ms. COUNTBLANK and exact MATCH showed no comparable step.

## Fragmented blanks also cost memory in indexed searches

Keep 2,047 blanks in 4,096 positions. Put them together immediately after
the first value or alternate them with numbers. For 256 readers the table
shows full calculation time in ms and DNA peak private memory in MiB.

| Operation | DNA together | DNA alternating | Peak together | Peak alternating | Excel together | Excel alternating |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| MATCH last number | 2.74 | 70.81 | 4.72 | 21.18 | 3.15 | 3.37 |
| MATCH first number | 1.54 | 1.42 | 4.49 | 4.79 | 1.03 | 1.21 |
| COUNTBLANK | 20.38 | 123.86 | 4.71 | 20.93 | 1.35 | 1.60 |
| COUNTIF | 5.85 | 138.38 | 4.84 | 21.11 | 1.92 | 2.51 |
| SUM | 2.66 | 196.16 | 4.74 | 20.95 | 1.40 | 1.71 |
| SUM with zeros | 2.23 | 2.47 | 6.36 | 6.32 | 1.90 | 2.21 |

Both MATCH variants use the same data. Searching for 1 stops at the
first cell. Searching for 2 must reach the last cell. With a last-cell
hit, the peak before first calculation was 3.74 MiB in both cases.
Immediately after calculation, before checking any answers, it was
3.78 versus 12.53 MiB. With alternating blanks, cutting either the
reader count or the range length by four reduced the final peak from
21.18 MiB to 8.04 or 8.55 MiB respectively.

## Where the cost comes from

The [calculation reader](../../crates/calc-engine/src/recalc.rs#L8884)
records the blank runs it encountered alongside a shared total or a
copy of the values. [Lines::keep_sum](../../crates/calc-engine/src/lines.rs#L76)
declines a total above 32 runs. [Lines::keep_cells](../../crates/calc-engine/src/lines.rs#L114)
applies the same limit to the cell cache. Averages and sums can reuse
the total itself. Other functions can still have work to do per reader
even with shared values.

Exact MATCH has a [separate index](../../crates/calc-engine/src/lines.rs#L125).
An [indexed lookup](../../crates/calc-engine/src/read.rs#L3061) still returns
the blank runs it passed. The [reader](../../crates/calc-engine/src/recalc.rs#L8879)
records them again for each formula. The timing and memory results are
consistent with this additional work. Process peaks alone cannot attribute
bytes to a particular allocation.

## Reproduce

See the [workbook definitions and size limits](README.md#changing-the-arrangement-of-blanks).
Use PowerShell 7 from the repository root after the optimized build.

```powershell
$options=@{Aggregate=$true; Runs=3; PrivateMiB=768; Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-g32,sum-g33' -Readers '32,128,512' -Inputs '256,1024,4096'
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-g1,sum-g16,sum-g30,sum-g31,sum-g34,sum-g35,sum-g64,sum-tail32,sum-tail33,sum-row32,sum-row33,sum-box32,sum-box33,source-g32,source-g33,filled-g32,filled-g33' -Readers 512 -Inputs 4096
& ./tools/scale-suite/run.ps1 @options -Shapes 'average-g32,average-g33,countif-g32,countif-g33,sumif-g32,sumif-g33,median-g32,median-g33,max-g32,max-g33,countblank-g32,countblank-g33,match-g32,match-g33' -Readers 256 -Inputs '512,4096'
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-packed,sum-alternating,match-packed,match-alternating,front-packed,front-alternating,countif-packed,countif-alternating,countblank-packed,countblank-alternating,filled-packed,filled-alternating' -Readers '64,256' -Inputs '1024,4096'
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-g32,sum-g33,source-g32,source-g33' -Readers 512 -Inputs 4096 -Threads 4
```

Windows x64, native `perf` build of `448c1aee790f834c2f6212f3a8de3ed62a184603`.
Harness SHA-256 `2D2690DBEECA451DA8FE174356BCF3B66A730333119442313E381C9D9319AF98`.
One requested DNA thread except the four-thread repeat. Guarded private
Excel 16.0 build 20729 reported 16 calculation threads. Both engines
used the same hash-checked files. Times are medians of three samples
in milliseconds. The [CSV](gaps-448c1aee7.csv) records microseconds and
bytes, including full and edit timing ranges.

Each DNA sample uses a new process. Setup, open, validation and save are
outside the calculation and edit timers. Reported DNA private memory peaks
are cumulative. The final reading includes the saved-file checks. Excel
memory was not measured. Excel timers include COM for CalculateFull after
a warm-up and for the automatic A1 edit. Compare trends within each engine.

All reader cells passed exact integer checks, including after the edit.
DNA published the expected formula count in every measured pass and
passed the saved-cache and reopened calculation checks.
