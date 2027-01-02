# The order and names of unrelated worksheets affect recalculation

Moving the same data sheet from first to last among 128 data sheets
raised a repeated edit from **4.95 to 52.10 ms** in DNA. Excel took
8.13 and 7.56 ms. The 512 formulas, the sheet they requested and
every data value stayed the same. Only worksheet order changed.

[Generator](tabs.ps1) · [Parameters](README.md#looking-up-worksheets) ·
[All measurements](tabs-66102d6db.csv)

The tables give medians in milliseconds. Sheet1!A1 starts at 1, changes
to 2, returns to 1 (restore) and changes to 2 again (repeat). Timings
are for the repeat unless labeled otherwise. Sheet counts exclude the
summary sheet.

## Moving one sheet

In `order` the target swaps places with another data sheet. Each reader
contains the following formula. The target holds 128. The subtraction
makes a wrong lookup visible when the suite checks the result.

```excel
=INDIRECT("D_Company_Expense_Report_128"&"!A1")-128+$A$1+ROW()
```

The MAP comparison uses one formula with 512 calls in its LAMBDA.
Dashes mark positions where we ran only the separate formulas.

| Data position | DNA cells | DNA MAP | Excel cells | Excel MAP |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 4.95 | 4.30 | 8.13 | 9.17 |
| 2 | 6.18 | — | 7.66 | — |
| 4 | 6.44 | — | 9.67 | — |
| 8 | 7.03 | — | 9.66 | — |
| 16 | 10.07 | — | 8.35 | — |
| 32 | 15.77 | — | 8.67 | — |
| 48 | 20.66 | — | 9.49 | — |
| 64 | 27.61 | 25.25 | 8.76 | 7.62 |
| 80 | 32.95 | — | 8.26 | — |
| 96 | 37.40 | — | 6.89 | — |
| 112 | 44.52 | — | 9.62 | — |
| 128 | 52.10 | 46.64 | 7.56 | 8.21 |

All three DNA repeat times at position 1 fell between 4.93 and 5.66 ms.
At position 128 they ranged from 48.37 to 64.79 ms. Dispatch took
0.26 and 0.30 ms. Full recalculation took 4.73 and 55.46 ms. With
a direct reference to the same cell, repeat took 2.79 and 3.21 ms.
Median process peak private memory for INDIRECT was 5.58 and 5.55 MiB.

## Renaming only the other sheets

In `names` the final sheet is the target. The first four cases keep
its name, position and all 512 formulas fixed. Only the other 127 names
change. Each contains the same words and three digits. The digits
follow D, Company, Expense or Report respectively. For example, data sheet 1
moves from D_001_Company_Expense_Report to D_Company_Expense_Report_001.
The SHEET column asks for the sheet number by name without fetching
the cell value.

| Naming pattern | DNA INDIRECT | DNA SHEET | Excel INDIRECT | Excel SHEET |
| --- | ---: | ---: | ---: | ---: |
| others | 15.77 | 19.08 | 9.43 | 4.09 |
| early | 30.96 | 31.78 | 10.83 | 4.10 |
| late | 39.49 | 38.49 | 8.11 | 4.28 |
| tail | 65.88 | 59.65 | 8.90 | 4.55 |
| front | 19.80 | 17.66 | 12.37 | 5.11 |
| alone | 19.94 | 18.71 | 6.74 | 4.35 |
| short | 15.66 | 15.53 | 7.30 | 5.36 |

For `front`, every sheet puts its digits after D. For `alone` only
the target does. The short names look like D_001. The `tail` repeat
in the separate `tabs` batch was 50.61 ms, so use the direction and
scale of the effect rather than a precise multiplier. In that batch
SHEET with a text name took 48.55 ms at the last position. SHEET with
a reference took 4.40 ms. Looking up a missing name and checking for
#N/A took 57.37 ms.

[Resolving a sheet name](../../crates/calc-engine/src/read.rs#L748)
walks the list from the beginning. After a failed exact comparison,
the code converts the stored name from UTF-16 and compares uppercased
characters until they differ. Both [binding a sheet qualifier](../../crates/calc-fml/src/reference/bind.rs#L857)
and [SHEET with text](../../crates/calc-engine/src/read.rs#L3453)
use this lookup. A longer common prefix adds work even when the target
name stays fixed. The tests do not time the conversion separately.

## Varying readers and sheet count independently

First hold 512 formulas fixed and vary the number of data sheets.
First and last mean INDIRECT against those sheets, using tail names.

| Data sheets | DNA first | DNA last | Excel first | Excel last |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 5.12 | 7.58 | 5.83 | 6.70 |
| 32 | 6.43 | 17.03 | 7.23 | 7.69 |
| 128 | 5.23 | 50.61 | 7.06 | 9.76 |

Now hold the workbook at 96 data sheets. Shared puts the last lookup
in one helper cell. Four-worker results replay the same files.

| Readers | DNA first | DNA last | DNA shared | DNA last, 4 workers | Excel first | Excel last |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 0.43 | 2.80 | 0.30 | 3.03 | 3.48 | 3.00 |
| 128 | 1.38 | 11.47 | 0.65 | 9.43 | 2.84 | 2.96 |
| 512 | 5.35 | 39.20 | 2.18 | 39.34 | 6.34 | 6.98 |
| 2048 | 18.03 | 155.60 | 8.52 | 55.10 | 19.63 | 21.75 |

Finally increase the two dimensions together (`small`, `diagonal`,
`medium`, `slope`, `tabs`). Direct always reads the last sheet.

| Readers | Sheets | DNA last | DNA first | DNA direct | Excel last | Excel first | Excel direct |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 8 | 0.62 | 0.40 | 0.20 | 1.73 | 1.39 | 1.36 |
| 64 | 16 | 1.34 | 0.79 | 0.77 | 2.62 | 2.50 | 1.37 |
| 128 | 32 | 4.55 | 1.35 | 0.78 | 2.83 | 2.24 | 1.27 |
| 256 | 64 | 15.32 | 2.93 | 1.58 | 5.24 | 3.57 | 2.55 |
| 512 | 128 | 50.61 | 5.23 | 3.58 | 9.76 | 7.06 | 2.70 |

With 16 times as many readers and sheets, repeat for the last sheet
grew about 82× versus 13× for the first. A scan per lookup can take
work proportional to readers times sheet position, a quadratic term
when the two grow together. These measurements include other work.

## Changing the target of a single spill

In `peak`, MAP makes 2,048 lookups among 128 data sheets. Switch goes
from first to last on the edit. Back goes from last to first. With
once, the same choice is made outside MAP and added to SEQUENCE.

| Case | DNA full | DNA restore | DNA repeat | Excel restore | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: |
| map-indirect-switch-tail | 17.49 | 17.58 | 195.73 | 15.54 | 24.65 |
| map-indirect-back-tail | 197.04 | 196.78 | 16.08 | 22.80 | 13.93 |
| map-indirect-switch-front | 15.86 | 15.47 | 63.49 | 15.75 | 51.45 |
| once-indirect-switch-tail | 3.98 | 4.05 | 3.89 | 2.68 | 3.06 |
| map-text-switch-tail | 15.75 | 15.32 | 195.35 | 4.51 | 91.27 |

The expensive direction reversed with the target. Excel also shows
a large difference for SHEET inside MAP, rising from 4.51 to 91.27 ms
on the last row. Moving the digits to the front helped DNA but slowed
the Excel repeat for INDIRECT in this batch. For the switch
case the three repeats took 191.24–196.30 ms versus 3.83–4.60 ms
for once. Dispatch took 0.14 ms in each. Median process peak private
memory was 6.59 and 6.90 MiB. The `cycle` batch instead visits one
data sheet after another, constructing the three digits inside MAP.
For 512 results across 128 sheets, DNA took 30.46 ms with digits
last, 17.61 ms with digits first and 7.63 ms for a name length check.

### Changing the value on the data sheet

In `live` the last sheet's A1 is a formula depending on Sheet1!A1.
No reader directly uses the edit. This tests whether a change reaches
all 512 outputs through the cross-sheet dependency.

| Case | DNA full | DNA restore | DNA repeat | Excel restore | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: |
| indirect-live-tail | 47.45 | 49.84 | 53.97 | 8.10 | 7.40 |
| direct-live-tail | 2.53 | 2.52 | 2.51 | 1.88 | 2.40 |
| indirect-live-front | 17.19 | 18.09 | 16.45 | 12.60 | 13.19 |
| shared-indirect-live-tail | 3.26 | 2.80 | 2.70 | 2.57 | 2.25 |
| map-indirect-live-tail | 49.59 | 53.20 | 50.83 | 9.56 | 8.52 |
| once-indirect-live-tail | 1.04 | 1.04 | 1.01 | 2.15 | 3.65 |

## 3D references and calculated inputs

In `full` each of 512 readers sums the same cell across all 128 data
sheets, or reads one shared result. The chain links every data sheet
to the previous sheet. The first one reads the input. The all case
uses literal data and adds the edit separately. SHEETS only counts
sheets in the span.

| Case | DNA full | DNA restore | DNA repeat | Excel restore | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: |
| sum-all-tail | 98.05 | 101.21 | 99.57 | 2.34 | 2.28 |
| sum-chain-tail | 106.15 | 105.82 | 107.04 | 3.14 | 3.04 |
| shared-sum-all-tail | 3.48 | 2.83 | 2.73 | 2.00 | 2.05 |
| shared-sum-chain-tail | 2.63 | 2.82 | 2.51 | 2.02 | 2.13 |
| sheets-all-tail | 5.02 | 5.05 | 4.58 | 1.82 | 2.51 |

Sharing the chained total cut the DNA repeat from 107.04 to 2.51 ms.
Excel took 3.04 and 2.13 ms respectively. Even when the source values
were literals, the difference between shared and repeated totals
remained on the full calculation.

The [compiler](../../crates/calc-fml/src/eval/compile.rs#L2715)
can pass one argument per sheet for a 3D reference. Repeating the
sum here costs time and memory. Median peak private memory for the
chain was 27.1 MiB, falling to 6.5 MiB with a shared total. The
`chain` batch also compares forward and reverse chains, independent
formulas and just one live value at either end. These controls cannot
establish a scheduling fault on their own.

## Checks and reproduction

All 621 paired trials across 17 batches passed, covering 203 distinct
settings, 91 shapes and 201 distinct workbook hashes. Four settings
occur in two batches. The two position-128 controls reproduce the
corresponding last-sheet workbooks. All 60
four-worker replays also passed. Both engines checked every result in
B against its row number plus the edit after calculations and writes.
Excel also checked for a blank below the last result. DNA verified
publication counts and saved results on reopening and recalculating.
These probes cover exact integers. They do not exercise navigation.

Windows, [checkout 66102d6db](https://github.com/DnaCalc/DnaCalc/commit/66102d6db340887231bcb829c1d278201c811a18)
plus these scripts. We reused the SHA-256 verified [optimized binary
from 779a7e586](https://github.com/DnaCalc/DnaCalc/commit/779a7e586683c54e364334d1f3015207c8899488).
The calculation engine, sheet lookup and growth benchmark sources
matched. The binary predates host history and real-time data changes.
The cases use three single-cell writes and no real-time feeds.

One requested DNA worker except for `four`. Each sample uses a fresh
process. Open, initial calculation, full calculation, writes and saving
are timed separately. Dispatch is included in each write. Peaks include
setup, checks and saved-file work. Excel 16.0 build 20729 reported 16
calculation threads. One guarded private session opened the same hashed
inputs read-only. Excel timings include COM and automatic calculation
for writes. Open may include calculation. Answer checks follow each
timed step. Excel memory was not measured. Compare scaling within an
engine. The short COM timings in particular vary.

Run from the repository root in PowerShell 7 with fresh output folders.
These commands run one guarded Excel session per batch. The last
command regenerates the same inputs for the four-worker run.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-TabBatch($Id,$N,$M,$Shapes){
    ./tools/scale-suite/run.ps1 -SheetRefs -Shapes $Shapes -Readers $N -Tabs $M `
        -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/tabs-$Id"
}
Invoke-TabBatch tabs '512' '8,32,128' 'local-tail,direct-last-tail,indirect-first-tail,indirect-last-tail,indirect-last-front,text-last-tail,text-first-tail,ref-last-tail,absent-tail'
Invoke-TabBatch readers '32,128,512,2048' '96' 'direct-last-tail,indirect-last-tail,indirect-first-tail,shared-indirect-last-tail,text-last-tail'
Invoke-TabBatch order '512' '128' 'indirect-last-tail-at1,indirect-last-tail-at2,indirect-last-tail-at4,indirect-last-tail-at8,indirect-last-tail-at16,indirect-last-tail-at32,indirect-last-tail-at48,indirect-last-tail-at64,indirect-last-tail-at80,indirect-last-tail-at96,indirect-last-tail-at112,indirect-last-tail-at128,direct-last-tail-at1,direct-last-tail-at128,map-indirect-last-tail-at1,map-indirect-last-tail-at64,map-indirect-last-tail-at128'
Invoke-TabBatch names '512' '128' 'indirect-last-short,indirect-last-front,indirect-last-others,indirect-last-early,indirect-last-late,indirect-last-tail,indirect-last-alone,text-last-short,text-last-front,text-last-others,text-last-early,text-last-late,text-last-tail,text-last-alone,absent-front,absent-tail'
Invoke-TabBatch change '512' '16,128' 'indirect-switch-tail,indirect-back-tail,direct-switch-tail,direct-back-tail,text-switch-tail,text-back-tail,ref-switch-tail,shared-indirect-switch-tail,shared-text-switch-tail'
Invoke-TabBatch map '1024' '8,128' 'map-indirect-switch-tail,map-indirect-back-tail,map-text-switch-tail,map-text-back-tail,once-indirect-switch-tail,once-text-switch-tail,map-length-switch-tail'
Invoke-TabBatch cycle '512' '8,128' 'indirect-cycle-tail,direct-cycle-tail,text-cycle-tail,ref-cycle-tail,map-indirect-cycle-tail,map-indirect-cycle-front,map-text-cycle-tail,map-length-cycle-tail'
Invoke-TabBatch fixed '1024' '128' 'map-indirect-last-tail,map-indirect-first-tail,map-indirect-last-others,map-text-last-tail,map-text-first-tail,map-text-last-others,once-indirect-last-tail,once-text-last-tail'
Invoke-TabBatch totals '128' '8,32,128' 'sum-all-tail,sum-early-tail,sum-late-tail,shared-sum-all-tail,sheets-all-tail,sheets-late-tail,total-tail'
Invoke-TabBatch small '32' '8' 'indirect-last-tail,indirect-first-tail,text-last-tail,direct-last-tail'
Invoke-TabBatch medium '128' '32' 'indirect-last-tail,indirect-first-tail,text-last-tail,direct-last-tail'
Invoke-TabBatch live '512' '16,128' 'direct-live-tail,indirect-live-tail,indirect-live-front,map-indirect-live-tail,once-indirect-live-tail,shared-indirect-live-tail'
Invoke-TabBatch chain '128' '16,128' 'sum-start-tail,sum-finish-tail,sum-parallel-tail,sum-chain-tail,sum-reverse-tail,shared-sum-chain-tail'
Invoke-TabBatch full '512' '128' 'sum-all-tail,sum-chain-tail,sheets-all-tail,shared-sum-all-tail,shared-sum-chain-tail'
Invoke-TabBatch peak '2048' '128' 'map-indirect-switch-tail,map-indirect-back-tail,map-indirect-switch-front,once-indirect-switch-tail,map-text-switch-tail'
Invoke-TabBatch diagonal '64' '16' 'indirect-last-tail,indirect-first-tail,text-last-tail,direct-last-tail'
Invoke-TabBatch slope '256' '64' 'indirect-last-tail,indirect-first-tail,text-last-tail,direct-last-tail'
./tools/scale-suite/run.ps1 -SheetRefs -Shapes 'direct-last-tail,indirect-last-tail,indirect-first-tail,shared-indirect-last-tail,text-last-tail' -Readers '32,128,512,2048' -Tabs '96' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/tabs-four
```
