# The cost of resolving a column in an Excel table

[Generator](records.ps1) · [Parameters](README.md#structured-references-in-excel-tables) · [All medians and ranges](records-4f0116bda.csv)

One table, one data row, one cell to read. Two different operations in DNA
get more expensive as **unused columns** join the table.

* With `INDIRECT`, the extra work comes back on every edit, even when
  every element of one spill asks for the **first** column.
* With ordinary structured references, look at **first calculation**
  and count the different formulas. Hundreds of copies of one formula
  can hide most of the cost.

N is the result count in column B. M is the number of headings starting
in C1. Unless specified, the table Ledger covers all M columns. A1
changes from 1 to 2, back to 1 and again to 2. Repeat is the last change.
Times are medians of three runs in **milliseconds**. Compare slopes within
each engine. DNA used one worker here and Excel reported 16 threads.

## First field versus last field

In `map-first-wide`, each call inside MAP reads
`SUM(INDIRECT("Ledger[Key0001]"))`. The target, formula text, table height
and output length stay fixed as M grows from 8 to 2,048. DNA repeat
rises from 0.86 to 14.33 ms. Excel stays between 2.24 and 2.52 ms across
the four widths. Asking for the last field costs more in both engines.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `map-first-wide` | 128 | 8 | 2.50 | 0.91 | 2.17 | 0.86 | 2.34 |
| `map-first-wide` | 128 | 128 | 4.17 | 1.74 | 1.94 | 1.80 | 2.49 |
| `map-first-wide` | 128 | 512 | 9.20 | 4.53 | 2.26 | 5.17 | 2.24 |
| `map-first-wide` | 128 | 2048 | 29.08 | 13.82 | 2.58 | 14.33 | 2.52 |
| `map-last-wide` | 128 | 2048 | 39.57 | 19.76 | 13.30 | 19.61 | 9.96 |
| `once-last-wide` | 128 | 2048 | 1.91 | 0.84 | 1.58 | 0.61 | 1.98 |
| `let-last-wide` | 128 | 2048 | 1.56 | 0.45 | 1.49 | 0.63 | 2.03 |
| `text-last-wide` | 128 | 2048 | 26.05 | 21.57 | 8.72 | 20.07 | 9.31 |
| `field-last-wide` | 128 | 2048 | 1.84 | 0.84 | 0.88 | 1.02 | 1.17 |
| `local-last-wide` | 128 | 2048 | 2.02 | 1.29 | 1.58 | 1.43 | 1.77 |
| `whole-last-wide` | 128 | 2048 | 1.88 | 0.84 | 1.01 | 0.97 | 1.27 |

Moving the lookup outside MAP (`once` or `let`) still returns the whole
spill. The individual formulas in `text` repeat the lookup without MAP.
`local` keeps INDIRECT but passes a cell address. `field` reads the field
directly and `whole` uses INDEX on the table's data section. Only the
forms resolving structured text repeatedly show the large recurring cost.

### Hold the worksheet constant

Leave the formulas, cell addresses, headings and values untouched. Change
only which columns belong to Ledger. In `solo`, just the last column
belongs. With 4,096 headings, DNA repeat falls from 39.74 to 0.81 ms
in MAP and from 40.78 to 1.28 ms in individual formulas.
DNA dispatch alone takes 0.21 ms for the wide MAP. Excel also slows
on the last field, with wide MAP repeats ranging from 26.89 to
112.53 ms. Avoid ranking the engines on that noisy point. For distinct
direct formulas (`-id`), the large difference is in the first calculation.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `field-last-solo-id` | 128 | 4096 | 4.05 | 0.87 | 0.93 | 0.95 | 1.32 |
| `text-last-solo` | 128 | 4096 | 2.18 | 1.26 | 1.82 | 1.28 | 2.00 |
| `map-last-solo` | 128 | 4096 | 2.27 | 0.79 | 2.00 | 0.81 | 2.15 |
| `field-last-wide-id` | 128 | 4096 | 49.16 | 0.94 | 0.97 | 1.06 | 1.13 |
| `text-last-wide` | 128 | 4096 | 38.35 | 38.93 | 28.27 | 40.78 | 27.85 |
| `map-last-wide` | 128 | 4096 | 77.00 | 36.12 | 38.36 | 39.74 | 52.20 |

### Scale readers independently of columns

At M = 512 the DNA repeat for the last field grows from 1.51 through
6.58 to 23.67 ms as N goes from 32 through 128 to 512. At N = 512
the same column lookup grows from 4.14 through 8.56 to 23.67 ms as
M takes those values. The measured cost is consistent with a term
proportional to N × M. The matching single lookup takes 0.93, 0.84 and
0.90 ms across those widths. See batch `matrix` for the full grid.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `map-last-wide` | 1024 | 256 | 49.46 | 26.10 | 15.03 | 24.41 | 14.08 |
| `once-last-wide` | 1024 | 256 | 3.68 | 1.60 | 1.43 | 1.60 | 1.69 |
| `map-last-wide` | 1024 | 1024 | 154.04 | 80.60 | 33.11 | 77.29 | 35.24 |
| `once-last-wide` | 1024 | 1024 | 3.89 | 1.57 | 1.24 | 1.61 | 1.61 |
| `text-last-wide` | 1024 | 1024 | 95.91 | 83.27 | 32.83 | 85.19 | 33.72 |
| `field-last-wide` | 1024 | 1024 | 7.30 | 5.83 | 1.53 | 6.19 | 1.41 |
| `field-last-wide-id` | 1024 | 1024 | 110.29 | 6.67 | 0.93 | 6.70 | 1.20 |
| `address-last-wide-id` | 1024 | 1024 | 26.02 | 6.51 | 1.98 | 6.52 | 1.45 |
| `text-last-wide` | 4096 | 128 | 83.63 | 85.27 | 38.66 | 78.08 | 34.78 |
| `map-last-wide` | 4096 | 128 | 124.69 | 61.22 | 39.22 | 61.24 | 33.95 |
| `once-last-wide` | 4096 | 128 | 12.08 | 5.84 | 2.10 | 5.75 | 2.06 |

With four requested workers at 1,024 × 1,024, repeat for the separate
`text` formulas drops from 85.19 to 34.22 ms. The single MAP spill
takes 81.38 ms versus 77.29 with one worker. First calculation of
`field-last-wide-id` still takes 108.11 ms versus 110.29.

## How many different formulas need binding?

Hold 512 formulas, their lengths, ROW(), the target and the answers fixed.
Append `+10000-10000` and cycle through K such pairs (`-pK`). With 1,024
headings, increasing K from 1 to 512 adds 58.20 ms to DNA first calculation.
A direct cell reference with the same variations adds 14.11 ms. With just
16 headings the structured version adds 15.42 ms. The later edits
remain near 4 ms.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `field-last-wide-p1` | 512 | 1024 | 5.18 | 4.10 | 1.50 | 4.43 | 1.33 |
| `field-last-wide-p8` | 512 | 1024 | 6.20 | 3.65 | 1.07 | 4.49 | 1.39 |
| `field-last-wide-p32` | 512 | 1024 | 8.66 | 4.30 | 1.01 | 4.44 | 1.23 |
| `field-last-wide-p128` | 512 | 1024 | 21.52 | 4.15 | 1.24 | 4.29 | 1.49 |
| `field-last-wide-p256` | 512 | 1024 | 35.03 | 4.36 | 1.11 | 4.88 | 1.27 |
| `field-last-wide-p512` | 512 | 1024 | 63.38 | 3.94 | 1.38 | 4.03 | 1.08 |
| `address-last-wide-p1` | 512 | 1024 | 4.76 | 3.67 | 1.19 | 3.74 | 1.77 |
| `address-last-wide-p512` | 512 | 1024 | 18.87 | 4.21 | 1.11 | 4.21 | 1.22 |
| `field-last-solo-p512` | 512 | 1024 | 19.67 | 4.01 | 1.14 | 4.06 | 1.61 |

The separate `width` batch uses row numbers in place of ROW(). The
first field alone goes from 7.65 ms at M = 1 to 37.51 ms at 2,048.
Even INDEX on `Ledger[#Data]` with a numeric column pays much of that
cost. Naming both ends of a single-field span is more expensive again.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `field-first-wide-id` | 256 | 2048 | 37.51 | 1.76 | 0.97 | 1.81 | 1.41 |
| `field-last-wide-id` | 256 | 2048 | 43.64 | 1.65 | 0.93 | 1.73 | 1.31 |
| `whole-last-wide-id` | 256 | 2048 | 38.28 | 1.63 | 0.98 | 1.80 | 1.30 |
| `span-last-wide-id` | 256 | 2048 | 56.99 | 1.61 | 0.93 | 1.72 | 1.10 |
| `address-last-wide-id` | 256 | 2048 | 7.63 | 1.84 | 0.92 | 2.42 | 1.27 |

## How much of each heading has to match?

All names here have the same length. Move 96 identical characters
from after the four digits (`early`) to before them (`late`).
DNA repeat barely changes for the first field. For the last field
it more than doubles. The direct formulas show the effect during
first calculation. Excel also pays more for a late difference in the
last field (6.27 to 20.95 ms for individual INDIRECT formulas). INDEX
on #Data skips the search for a field name.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `text-first-early` | 128 | 1024 | 10.25 | 13.84 | 2.28 | 9.66 | 2.25 |
| `text-first-late` | 128 | 1024 | 10.00 | 9.71 | 1.72 | 9.46 | 2.31 |
| `text-last-early` | 128 | 1024 | 14.53 | 13.80 | 5.67 | 13.31 | 6.27 |
| `text-last-late` | 128 | 1024 | 30.83 | 29.17 | 24.17 | 29.47 | 20.95 |
| `map-last-early` | 128 | 1024 | 22.89 | 10.35 | 6.04 | 12.20 | 4.73 |
| `map-last-late` | 128 | 1024 | 55.96 | 27.49 | 18.22 | 29.03 | 18.96 |
| `field-last-early-id` | 128 | 1024 | 14.66 | 0.89 | 0.96 | 1.00 | 1.41 |
| `field-last-late-id` | 128 | 1024 | 32.41 | 0.99 | 2.77 | 1.02 | 1.20 |
| `whole-last-late-id` | 128 | 1024 | 15.88 | 0.92 | 0.99 | 0.95 | 1.15 |

Two more controls vary the destination instead of the length of its
name. The `partition` batch places a separate one-column table on each
field. At M = 256, individual INDIRECT readers take 2.53, 3.44 and
4.34 ms in DNA for the first, middle and last tables. Resolving the
last field of one wide table takes 7.23 ms. Excel shows the reverse
ordering for that last field, with 6.87 ms across separate tables and
4.05 ms in one wide table. In `moving`, rotating the
requested field on each edit still shows a penalty for a long shared
prefix (17.86 versus 9.20 ms for MAP at N = M = 256).

## Changing the value or the destination

In `live`, only the last table value reads A1. An edit must reach
each output through that value. In `cycle`, each reader advances to a
different column and eventually wraps. Both retain the repeated lookup
cost. In `toggle`, switching to the first column at M = 1,024 still
costs DNA 9.03 ms inside MAP versus 10.52 ms switching to the last
column. Excel takes 2.23 and 4.97 ms respectively. The `body` batch extends
the table to row N. An ordinary #This Row reference stays inexpensive
even at 1,024 columns.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `field-live-wide` | 256 | 1024 | 2.34 | 1.38 | 1.24 | 1.36 | 1.48 |
| `text-live-wide` | 256 | 1024 | 22.75 | 22.81 | 10.41 | 21.22 | 10.80 |
| `map-live-wide` | 256 | 1024 | 42.17 | 20.81 | 9.35 | 20.53 | 8.88 |
| `once-live-wide` | 256 | 1024 | 1.72 | 0.49 | 1.48 | 0.45 | 1.84 |
| `map-cycle-wide` | 256 | 1024 | 48.24 | 21.19 | 4.28 | 19.54 | 4.03 |
| `local-cycle-wide` | 256 | 1024 | 5.81 | 4.53 | 1.88 | 5.50 | 2.10 |
| `whole-cycle-wide` | 256 | 1024 | 4.50 | 3.14 | 1.06 | 3.18 | 1.51 |
| `this-last-wide` | 256 | 1024 | 2.06 | 1.11 | 0.89 | 1.18 | 1.48 |
| `row-last-wide` | 256 | 1024 | 2.72 | 1.60 | 1.02 | 1.62 | 1.46 |
| `row-last-wide-id` | 256 | 1024 | 26.61 | 1.64 | 0.92 | 1.78 | 1.21 |
| `point-last-wide` | 256 | 1024 | 2.79 | 1.62 | 1.23 | 1.68 | 1.53 |

## Where to look

* [Resolving text as a table reference](../../crates/calc-fml/src/reference/text.rs#L276)
  calls the [structured reference binder](../../crates/calc-fml/src/reference/structured.rs#L567).
  The engine [searches tables by name](../../crates/calc-engine/src/read.rs#L804)
  and [clones the column list](../../crates/calc-engine/src/read.rs#L906)
  even when the first field will match.
* [Column lookup](../../crates/calc-fml/src/reference/structured.rs#L94)
  scans names from the start. A [span](../../crates/calc-fml/src/reference/structured.rs#L614)
  resolves both ends. The first-field and long-prefix controls help
  distinguish the width cost from the cost of comparing names.
* [Plan reuse](../../crates/calc-engine/src/recalc.rs#L1670) explains
  why counting formula cells alone can miss the first-calculation effect.
  The measurements suggest where to profile. They do not attribute
  exact amounts of time to these operations or prove asymptotic bounds.

## Checks and reproduction

All 954 paired trials passed, covering 318 batch settings with 308 distinct
shape and size combinations. The 108 additional DNA trials repeated the
`readers` batch with four workers. Workbook hashes matched across engines,
replays and regeneration. Every phase checked every B result for its row
number plus A1. Excel also checked the next cell was blank. DNA checked
publication counts, cached values after save and reopen, and the
recalculated values on reopen. No navigation was timed here.

* Windows, checkout `4f0116bda`. Reused the native perf build from
  `9433c0ba3` with identical engine and harness sources. Executable SHA-256
  `5CC597768E023E89EB4FB44982B9431F065D60C656FBE74643C2986867BB9B18`.
  Each DNA sample used a fresh process. First calculation excludes
  import. Edit times include dispatch, calculation and publication.
* Excel 16.0 build 20729 used one guarded private session for the paired
  workbooks. Open can include calculation. The warm-up CalculateFull
  precedes the timed full calculation. Excel timers include COM calls.
  There is no equivalent Excel first-calculation measurement.
* Setup and output checks are outside the calculation timers. CSV times
  are microseconds. Process peak private bytes and working set include
  checks and save. Peak private memory stayed below 28 MiB on DNA.
  At 1,024 × 1,024 the distinct direct field and cell formulas both
  peaked near 9.6 MiB despite their different first-calculation times.
  Excel memory was not sampled.

Run from the repository root in PowerShell 7 with fresh output directories.
Choose any batch after defining the function. The commands start a separate
guarded Excel session per paired batch.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-RecordsBatch($Id,$N,$M,$Shapes){
    ./tools/scale-suite/run.ps1 -Records -Shapes $Shapes -Readers $N -Inputs $M `
        -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/records-$Id"
}
Invoke-RecordsBatch spill '128' '8,128,512,2048' 'map-last-wide,once-last-wide,let-last-wide,map-first-wide,text-last-wide,field-last-wide,local-last-wide,whole-last-wide'
Invoke-RecordsBatch readers '16,256,1024' '256,1024' 'map-last-wide,once-last-wide,text-last-wide,field-last-wide,field-last-wide-id,address-last-wide-id'
Invoke-RecordsBatch width '256' '1,32,512,2048' 'field-first-wide-id,field-middle-wide-id,field-last-wide-id,field-last-wide,whole-last-wide-id,span-last-wide-id,pick-last-wide-id,address-last-wide-id'
Invoke-RecordsBatch alone '128' '16,1024,4096' 'field-first-solo-id,field-last-solo-id,whole-last-solo-id,text-last-solo,map-last-solo,field-last-wide-id,text-last-wide,map-last-wide'
Invoke-RecordsBatch live '256' '64,1024' 'field-live-wide,field-live-wide-id,pick-live-wide,whole-live-wide,address-live-wide,text-live-wide,map-live-wide,once-live-wide'
Invoke-RecordsBatch toggle '128' '32,1024' 'text-flip-wide,text-reverse-wide,map-flip-wide,map-reverse-wide,whole-flip-wide,whole-reverse-wide,local-flip-wide'
Invoke-RecordsBatch cycle '256' '8,256,1024' 'text-cycle-wide,map-cycle-wide,local-cycle-wide,whole-cycle-wide,text-cycle-wide-id'
Invoke-RecordsBatch body '256' '8,128,1024' 'this-first-wide,this-last-wide,row-last-wide,row-last-wide-id,point-last-wide,line-last-wide,line-last-wide-id'
Invoke-RecordsBatch reuse '512' '16,1024' 'field-last-wide-p1,field-last-wide-p8,field-last-wide-p32,field-last-wide-p128,field-last-wide-p256,field-last-wide-p512,address-last-wide-p1,address-last-wide-p512,field-last-solo-p512,text-last-wide-p1,text-last-wide-p512'
Invoke-RecordsBatch captions '128' '16,256,1024' 'text-first-early,text-first-late,text-last-early,text-last-late,map-last-early,map-last-late,field-last-early-id,field-last-late-id,whole-last-late-id'
Invoke-RecordsBatch partition '256' '8,64,256' 'field-first-split-id,field-last-split-id,text-first-split,text-middle-split,text-last-split,map-last-split,text-last-wide,field-last-wide-id'
Invoke-RecordsBatch moving '256' '32,256' 'map-cycle-split,text-cycle-split,whole-cycle-split,text-cycle-wide,map-cycle-wide,map-cycle-late,map-cycle-early'
Invoke-RecordsBatch mass '4096' '16,128' 'field-last-wide,field-last-wide-id,address-last-wide-id,text-last-wide,map-last-wide,once-last-wide,this-last-wide'
Invoke-RecordsBatch matrix '32,128,512' '32,128,512' 'map-first-wide,map-last-wide,once-last-wide'
./tools/scale-suite/run.ps1 -Records -Shapes 'map-last-wide,once-last-wide,text-last-wide,field-last-wide,field-last-wide-id,address-last-wide-id' -Readers '16,256,1024' -Inputs '256,1024' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/records-four
```
