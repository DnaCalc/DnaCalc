# Changing spills can make unrelated totals expensive

Moving 256 SEQUENCE formulas from C1:C256 to C257:C512 cut DNA's
median edit from **779 ms to 19 ms**. Excel took 10.69 and 8.65 ms.
The 256 SUM formulas stayed in B1:B256. They never read the spills,
and the spills never touched the 16,384 numbers being summed.

[Workbook definitions](README.md#shared-ranges-and-changing-spills) · [Measurements for 201 configurations and 630 paired trials](interleave-34206e4b0.csv)

## The same readers and inputs, different anchor rows

Each reader computes `ROW()+IF(SUM($G$1:$G$16384)=134225920,$A$1,0)`.
G holds the integers 1 to 16,384. Each array computes
`SEQUENCE(1,$A$1,$A$1,0)`. A1 goes from 1 to 2, back to 1, then to 2.
The common input makes both sets recalculate. The reader formulas have
no dependency on the arrays or their check cells. B257:B512 separately
check C and D, including the cleared cells after shrinking.

| Layout | DNA full ms | Edit ms | Restore ms | Repeat ms | Peak private MiB | Excel edit ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Beside the readers | 9.46 | 778.94 | 830.86 | 738.69 | 10.05 | 10.69 |
| Below the readers | 10.55 | 19.37 | 16.85 | 17.97 | 9.71 | 8.65 |
| One 256-row array beside the readers | 12.40 | 15.20 | 16.91 | 15.89 | 9.35 | 11.57 |

DNA's three first edits ranged from 730–872 ms beside the readers and
16–24 ms below them. Dispatch took 1.03 and 0.94 ms respectively.
The first calculations with only one column filled took 13.10 and
13.21 ms. The extra work appears when the arrays change size.

### Vary the number of readers and inputs independently

Median first edit in ms. Halfway places the first C anchor after half
the readers. The INDEX control reads just the last number in G.

| Readers | Inputs | SUM beside | Halfway | Below | INDEX beside | INDEX below | Excel SUM beside | Excel SUM below |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 1,024 | 11.53 | 4.86 | 2.59 | 1.92 | 1.96 | 9.58 | 5.52 |
| 32 | 8,192 | 53.55 | 32.14 | 4.20 | 2.19 | 2.08 | 8.54 | 6.43 |
| 128 | 1,024 | 47.67 | 23.28 | 8.45 | 7.28 | 7.81 | 5.84 | 8.18 |
| 128 | 8,192 | 186.37 | 94.99 | 9.18 | 9.41 | 7.22 | 8.21 | 7.88 |

From 128 × 8,192 to 256 × 16,384, doubling both dimensions multiplied
the SUM edit by 4.18 beside the readers and 2.11 below. The first
pattern is consistent with repeated scans. These ratios describe the
measured sizes on a shared machine.

* **Another sheet.** Duplicate G on Data and reference only that copy.
  With 128 readers and 8,192 inputs the edit still took 245 ms beside
  versus 8.37 ms below. Excel took 5.16 and 5.51 ms. Reading the local
  copy in the same layout gave DNA 287 and 12.05 ms.
* **Existing spills.** Expanding two columns to three took 203 versus
  10.89 ms. With width fixed at two, initial creation took 221 versus
  9.00 ms, then the value-only edit took 9.03 versus 9.20 ms.
* **Worker count.** With four requested DNA workers and 128 readers of 8,192
  inputs, the side, halfway and below edits took 216, 103 and 7.73 ms.
  Reading the other sheet took 188 ms beside versus 7.58 ms below.

## Why two-row arrays can be worse than one-row arrays

Keep 128 reader formulas and the same 128 output rows beside them.
Change how many rows each array fills. The MATCH formulas look for
the last value among 4,096 IDs. First edits in ms follow.

| Rows per anchor | 1 | 2 | 3 | 4 | 8 | 16 | 32 | 128 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| SUM | 144.3 | 66.7 | 49.4 | 36.9 | 19.5 | 14.0 | 12.2 | 7.75 |
| MATCH | 46.1 | 118.7 | 61.3 | 54.7 | 27.8 | 18.2 | 11.0 | 8.57 |

At 256 readers and 16,384 inputs, MATCH took **313 ms with 256
anchors and 617 ms with 128 anchors**. Placing 256 anchors below
the readers took 27 ms. Excel took 29.34, 30.38 and 28.29 ms.

To keep the anchor count fixed, a separate set uses zero times the
previous result to alternate blocks of array formulas with blocks
of readers. Each B reader also checks the array on its row. At 128
readers and 4,096 inputs the first edit had the following costs.

| DNA ms | One at a time | Pairs | Triples | All arrays first |
| --- | ---: | ---: | ---: | ---: |
| SUM | 199.18 | 107.33 | 57.98 | 13.66 |
| MATCH | 37.34 | 107.68 | 83.50 | 12.87 |
| VLOOKUP | 66.29 | 111.79 | 77.04 | 13.21 |
| XMATCH | 54.41 | 107.68 | 76.22 | 14.57 |

The MATCH pairs cost 106–115 ms versus 37–61 ms individually.
Searching for the **first** ID instead took 18.63 and 16.95 ms.
The forced chain also affects Excel, where last-ID MATCH took 62.08
and 50.98 ms. Use the independent layouts above for comparisons
without the added chain.

Spacing the changes matters even with the same chain. When 64 of 128
anchors expanded, MATCH took 111 ms with every other anchor changing
versus 28.4 ms with the first 64 changing. SUM took 73 and 76 ms.

COUNTIF also slowed down. With the same 128 readers and 4,096 IDs,
counting matches for the last ID took 62.5 ms beside one-row arrays,
85.2 ms beside three-row arrays and 24.7 ms below the readers.
The [shared range values](../../crates/calc-engine/src/lines.rs#L98)
used by conditional aggregates are also cleared.

## Source leads

When a [spill changes its area](../../crates/calc-engine/src/recalc.rs#L8514),
the engine tells [calculation progress](../../crates/calc-engine/src/read.rs#L1371)
to [clear the lookup indexes, saved cells and SUM totals](../../crates/calc-engine/src/lines.rs#L149).
The clearing operation has no sheet or area parameter. This explains
why moving the input to a different sheet is a useful control.

[The second search of a range](../../crates/calc-engine/src/lines.rs#L125)
starts an index. Groups of two can repeatedly pay for building one
without a third search to benefit. The timings fit that explanation.
Counting cache clears, scans and index builds would test it directly.

## Reproduce

Use PowerShell 7 at the repository root. Each command uses a fresh
output folder. Commands follow the batch order in the CSV.

```powershell
cargo build --locked --profile perf -p xtask-harness
$options=@{Interleave=$true; Runs=3; PrivateMiB=768; Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-1,sum-all,match-1,match-all' -Readers '16,64,256' -Inputs '256,1024,4096'
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-1,sum-2,sum-3,sum-4,sum-8,sum-16,sum-32,sum-64,sum-all,match-1,match-2,match-3,match-4,match-8,match-16,match-32,match-64,match-all' -Readers 128 -Inputs 4096
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-1,sum-all,sum-free,sum-1-shrink,sum-all-shrink,sum-1-fixed,sum-all-fixed,sum-1-scalar,sum-all-scalar,match-1,match-2,match-all,match-free,match-2-shrink,match-2-fixed,match-2-scalar' -Readers 128 -Inputs 4096
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-1-local,sum-1-remote,sum-all-local,sum-all-remote,match-2-local,match-2-remote,match-all-local,match-all-remote,index-1-local,index-1-remote,sum-free-local,sum-free-remote' -Readers 128 -Inputs 8192
& ./tools/scale-suite/run.ps1 @options -Shapes 'lookup-1,lookup-2,lookup-3,lookup-all,xmatch-1,xmatch-2,xmatch-3,xmatch-all,front-1,front-2,front-all,index-1,index-2,index-all,countif-1,countif-2,countif-3,countif-all,zero-1,zero-2,zero-all' -Readers 128 -Inputs 4096
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-side,sum-halfway,sum-below,match-side,match-halfway,match-below,index-side,index-below' -Readers '32,128' -Inputs '1024,8192'
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-side-remote,sum-below-remote,sum-side-local,sum-below-local,sum-side-fixed,sum-below-fixed,sum-side-resize,sum-below-resize,sum-1-resize,sum-all-resize,match-2-resize,match-all-resize' -Readers 128 -Inputs 8192
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-1-every2,sum-1-every4,sum-1-every8,sum-1-every16,sum-1-every32,sum-1-pack2,sum-1-pack4,sum-1-pack8,match-1-every2,match-1-every4,match-1-every8,match-1-every16,match-1-every32,match-1-pack2,match-1-pack4,match-1-pack8' -Readers 128 -Inputs 4096
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-side,sum-side-height2,sum-side-height3,sum-side-height4,sum-side-height8,sum-side-height16,sum-side-height32,sum-side-heightAll,match-side,match-side-height2,match-side-height3,match-side-height4,match-side-height8,match-side-height16,match-side-height32,match-side-heightAll,index-side,index-side-heightAll' -Readers 128 -Inputs 4096
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-side,sum-below,sum-side-heightAll,match-side,match-side-height2,match-below' -Readers 256 -Inputs 16384
& ./tools/scale-suite/run.ps1 @options -Shapes 'countif-side,countif-side-height2,countif-side-height3,countif-side-height4,countif-side-height8,countif-side-height16,countif-below,countif-1,countif-2,countif-3,countif-4,countif-8,countif-all' -Readers 128 -Inputs 4096
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-side,sum-halfway,sum-below,sum-side-remote,sum-below-remote,sum-free,match-side,match-side-height2,match-below,index-side' -Readers 128 -Inputs 8192 -Threads 4
```

Windows x64 checkout `34206e4b0f6b59326a2f139ffe7f6ccd13b6b645`.
Reused the native perf build from `a9c41e37cfdf41ab8c6c2525c00275a31d656a78`
with the edit cycle published in `bcb661bf9`. The tested cache and
spill paths matched. Intervening engine changes concerned superseding
calculations and waiting add-in calls, which these fixtures never use.
Harness SHA-256 `E9CB981537550E335AD8AE2E4A4FF136C822D1C1F8F16A6BBD1D9531CF6FD9CB`.
One requested DNA worker except the four-worker repeat. Guarded private
Excel 16.0 build 20729 reported 16 calculation threads.

Tables use medians of three runs per point. Nine points repeat earlier
configurations as controls in another batch. Both engines opened the
same hash-checked files. The CSV uses microseconds and bytes. DNA
starts a fresh process per sample and records import, first calculation,
full calculation, writes with dispatch included and save separately.
Peak private memory covers the process through saved-file checks.
Excel memory was not measured. Excel full and edit times include COM
for CalculateFull after warm-up and the automatic A1 write respectively.

Generation and external checks are outside the calculation timers.
The check formulas themselves are included. Every B result passed after
each phase. DNA published the expected formula count and passed saved
cache and reopened calculation checks. This round omits navigation.
