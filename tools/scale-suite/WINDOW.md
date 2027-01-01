# The cost of moving both ends of a reference

A first edit took **558 ms** when 2,048 INDEX formulas each selected
the previous result from a moving window. Keeping the start of each range
at B1 reduced that to **20 ms**, even though the ranges were longer.
Reversing the edit and applying it again took about 18 ms in both cases.
Timing only a warmed full calculation would have missed this difference.

[Fixture definitions](README.md#sliding-references-between-formulas) · [160 configurations and 480 paired trials](window-a9c41e37c.csv)

## Same preceding cell, different work before evaluation

There are M seed formulas followed by N readers in B. In this example
M and N are both 2,048. The second sliding reader computes
`INDEX(B2:B2049,2048)+1`. The growing version computes
`INDEX($B$1:B2049,2049)+1`. Both select B2049. Every B cell has to change
when A1 changes. The three writes to A1 are 1 → 2 → 1 → 2.

| DNA | Initial ms | Full ms | First edit ms | Of which dispatch ms | Restore ms | Repeat ms | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Growing INDEX | 67.98 | 18.42 | 20.01 | 3.33 | 17.62 | 17.65 | 21.15 |
| Sliding INDEX | 724.98 | 16.30 | 558.13 | 542.44 | 16.62 | 17.80 | 170.57 |
| ROWS of sliding range | 691.28 | 18.01 | 591.46 | 574.70 | 17.79 | 17.78 | 170.80 |
| SUM in unselected IF branch | 712.04 | 16.13 | 578.62 | 563.07 | 17.18 | 17.32 | 170.92 |

Dispatch ends when the host accepts the edit, before stepping the pending
calculation. The 558 ms trials ranged from 530 to 602 ms. Excel first
edits took 26.12 ms for growing INDEX and 24.28 ms for sliding INDEX.
Excel's repeated edits took 22.49 and 24.75 ms.

* With 1,024 readers, increasing width from 64 to 1,024 raised median
  sliding dispatch from 6.25 to 131.59 ms. With width fixed at 1,024,
  increasing readers from 64 to 1,024 raised it from 5.68 to 131.59 ms.
  Doubling both from 1,024 to 2,048 took 4.1× as long. This looks like
  work per reader per position over these sizes.
* At 1,024 × 1,024, reversing the chain still took 130 ms for the first
  edit against 10.68 ms for the growing control. Four requested threads
  gave 129 versus 10.39 ms for the original pair. Holding the range start
  fixed for groups of 4, 16 or 64 readers reduced dispatch to 53.32,
  13.98 and 4.25 ms. The selected cell stayed the same.

The [reverse index](../../crates/calc-engine/src/graph.rs#L913) links
nested ranges with a common end at the same level. Sliding both ends
removes that opportunity. The [dependency graph for a calculation](../../crates/calc-engine/src/recalc.rs#L4913)
stores which groups each formula belongs to. The engine can reuse a
[full order](../../crates/calc-engine/src/recalc.rs#L6009) and an
[earlier edit's affected formulas](../../crates/calc-engine/src/recalc.rs#L5288).
These mechanisms fit the different timing and memory patterns. The tests
do not count individual graph operations.

## Even an unused reference in D costs more than the same reference in E

Keep 1,024 seeds and 1,024 readers in B. Put identical numbers in C, D,
E and F in every file. Only the column letter in the sliding references
changes. Here ROWS needs only the range length. None of the referenced
cells contains a formula, and none changes during the edit.

| Referenced column | DNA initial ms | DNA first edit ms | Dispatch ms | DNA repeat ms | Excel first edit ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| C | 127.70 | 119.46 | 109.98 | 10.14 | 2.29 |
| D | 136.10 | 114.12 | 105.70 | 9.02 | 2.23 |
| E | 14.82 | 10.45 | 1.29 | 9.64 | 2.98 |
| F | 16.05 | 9.48 | 1.05 | 9.22 | 3.59 |

Changing D to E lowered the first edit from 121.50 to 9.89 ms even for
`IF(0,SUM(range),0)`. INDEX of the literals fell from 117.08 to 11.83 ms.
With ROWS, moving from width 64 to 65 raised D dispatch from 4.50 to
9.03 ms. Width 256 to 257 raised it from 22.02 to 35.42 ms. E stayed
below 1 ms at all four widths. There was no comparable jump at 1,025.

For single-column references the [index blocks](../../crates/calc-engine/src/graph.rs#L333)
span four columns and start at A. B shares its block with C and D.
[Finding groups for a cell](../../crates/calc-engine/src/graph.rs#L847)
examines ranges in that block before testing whether they include the
column. Block heights start at 16 and grow fourfold. This offers a
source explanation for both boundaries.

## INDIRECT keeps costing time on later calculations

Median DNA times for 1,024 readers of width 1,024, in ms.

| Reference | Full | First edit | Restore | Repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: |
| Sliding INDEX | 10.47 | 141.06 | 9.41 | 10.71 | 7.39 |
| Sliding INDIRECT in A1 notation | 243.61 | 225.11 | 97.80 | 94.35 | 5.53 |
| Same INDIRECT text in relative R1C1 | 258.30 | 227.97 | 100.51 | 102.29 | 5.11 |
| INDIRECT of one preceding cell | 11.55 | 11.47 | 10.91 | 10.99 | 4.09 |
| INDIRECT of fixed range | 11.81 | 11.85 | 11.31 | 11.75 | 4.64 |
| Sliding OFFSET then INDEX | 13.90 | 13.30 | 12.93 | 12.82 | 2.01 |

With 512 readers, increasing width from 64 to 1,024 raised full
calculation for sliding INDIRECT from 10.39 to 89.91 ms. The same
change for OFFSET took it from 4.71 to 7.90 ms. These controls separate
the moving references from the general cost of volatile formulas. See
[dynamic dependencies](../../crates/calc-engine/src/recalc.rs#L8).

## Reproduce

Run the [optimized build](README.md) with this change to include the optional
`--edit-cycle` benchmark flag. In PowerShell 7 from the repository root
each command creates a new output folder.

```powershell
$options=@{Window=$true; Runs=3; PrivateMiB=768; Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'growing,sliding,extent,extent-literals' -Readers '64,256,1024' -Width '64,256,1024'
& ./tools/scale-suite/run.ps1 @options -Shapes 'direct,point,fixed,first,literals,extent-fixed,skipped,skipped-fixed,skipped-literals,reverse,reverse-direct,reverse-growing,indirect,indirect-point,indirect-fixed,relative,offset,block2,block4,block8,block16,block64,block256' -Readers 1024 -Width 1024
& ./tools/scale-suite/run.ps1 @options -Shapes 'indirect,indirect-point,indirect-fixed,relative,offset' -Readers '128,512' -Width '64,256,1024'
& ./tools/scale-suite/run.ps1 @options -Shapes 'sliding,extent' -Readers 1024 -Width '1,2,3,4,8,16,32'
& ./tools/scale-suite/run.ps1 @options -Shapes 'growing,sliding,extent,extent-literals,skipped,skipped-literals' -Readers 2048 -Width 2048
& ./tools/scale-suite/run.ps1 @options -Shapes 'growing,sliding,extent,indirect,offset' -Readers 1024 -Width 1024 -Threads 4
& ./tools/scale-suite/run.ps1 @options -Shapes 'rows-c,rows-d,rows-e,rows-f,index-c,index-d,index-e,index-f,skip-c,skip-d,skip-e,skip-f' -Readers 1024 -Width 1024
& ./tools/scale-suite/run.ps1 @options -Shapes 'rows-d,rows-e' -Readers 1024 -Width '15,16,17,63,64,65,255,256,257,1023,1025'
& ./tools/scale-suite/run.ps1 @options -Shapes 'sliding,block2,block4' -Readers 1024 -Width '255,257,1023,1025'
```

Windows x64, native `perf` engine revision `a9c41e37cfdf41ab8c6c2525c00275a31d656a78`
with the benchmark-only edit cycle in this change. Harness SHA-256
`E9CB981537550E335AD8AE2E4A4FF136C822D1C1F8F16A6BBD1D9531CF6FD9CB`.
One requested DNA thread except the four-thread repeat. Guarded private
Excel 16.0 build 20729 reported 16 calculation threads. Both engines read
the same hash-checked workbooks.

The [CSV](window-a9c41e37c.csv) gives times in microseconds and memory
in bytes. Tables use median milliseconds over three samples. Each DNA
trial starts a fresh process. Generation, import, validation and saving
are outside the calculation timers. DNA dispatch is included in edit
time. Peak private memory covers the process through the saved-file checks.
Excel memory was not measured. Excel timings include COM for CalculateFull
after warm-up and for writing A1 with automatic calculation. Compare
scaling within each engine.

Both engines checked all M + N results after each calculation and edit.
DNA published the expected formula count every time and passed the saved
cache and reopened calculation checks.
