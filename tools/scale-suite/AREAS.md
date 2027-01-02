# Building lists of references and intersecting them

With 16 formulas selecting one cell each, repeating a single input edit
took **55.62 ms** in DNA when INDEX selected from 1,024 individual
areas, versus **0.54 ms** when it selected the same position in a
single range. Excel took **3.54 and 2.22 ms**. Even counting the areas
without summing anything took DNA 59.13 ms. Grouping the entries
in pairs with parentheses reduced this to **7.33 ms**. Excel went
from 2.28 to 4.50 ms on those same files (`length` and `tree`).

A second result concerns four formulas with short references to named
ranges. Doubling the number of row and column bands made a particular
intersection nearly 14 times slower in DNA. Excel also slowed sharply
with that arrangement.

[Generator](areas.ps1) · [Usage](README.md#unions-and-intersections) ·
[Phase medians and ranges](areas-4974091d4.csv)

Times are medians in ms. A1 changes from 1 to 2, back to 1 (restore),
then to 2 again (repeat). Tables show repeat unless labeled otherwise.

## Rebuilding a list to retrieve one cell

The `length` batch uses 16 readers. The small versions below show the
operation before the generator adjusts it to a checkable result.
The area number switches from first to last on alternate edits.

```text
Count    =AREAS((A1,A2,A3,A4))
Pick     =INDEX((A1,A2,A3,A4),1,1,IF(A1=1,1,4))
Direct   =INDEX(A1:A4,IF(A1=1,1,4))
```

| Areas | DNA count | DNA pick | DNA direct | Excel count | Excel pick | Excel direct |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 1.73 | 1.84 | 0.58 | 2.76 | 1.46 | 1.51 |
| 128 | 2.73 | 4.72 | 0.51 | 2.30 | 2.09 | 2.18 |
| 256 | 8.25 | 12.66 | 0.56 | 3.87 | 2.34 | 2.00 |
| 512 | 23.07 | 21.94 | 0.50 | 2.38 | 3.06 | 2.44 |
| 1,024 | 59.13 | 55.62 | 0.54 | 2.28 | 3.54 | 2.22 |

The gap remained on full recalculation at 1,024 areas, 55.03 vs
0.33 ms for pick and direct. Dispatch of the repeat edit took 0.12
and 0.17 ms respectively. The native process reached median peak
private memory of 16.0 vs 3.5 MiB. For count, increasing the number
of formulas from 4 to 32 to 128 at 256 areas took 3.11, 19.81 and
58.13 ms. Excel took 1.80, 2.03 and 3.58 ms. With four requested DNA
workers the same files took 2.41, 13.82 and 65.44 ms. These small samples cannot rank the worker settings.

### Keeping all the references and changing only the parentheses

Compare `AREAS((A1,A2,A3,A4))` with `AREAS(((A1,A2),(A3,A4)))`.
The balanced version joins neighboring pairs repeatedly. Both contain
exactly the same references, in the same order. The `layout` batch
compares them side by side with 32 formulas and 768 entries each.

| Case | DNA full | DNA restore | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: |
| AREAS, flat | 87.69 | 89.12 | 82.46 | 3.34 |
| AREAS, balanced | 13.35 | 16.70 | 12.20 | 1.40 |
| AREAS, A1 repeated, flat | 84.24 | 74.20 | 75.25 | 1.65 |
| AREAS, A1 repeated, balanced | 14.07 | 17.23 | 11.82 | 1.94 |
| INDEX, flat | 77.96 | 88.13 | 75.97 | 3.99 |
| INDEX, balanced | 13.76 | 13.61 | 16.91 | 2.09 |
| SUM, flat | 139.94 | 130.08 | 133.10 | 4.56 |
| SUM, balanced | 72.42 | 70.88 | 66.16 | 3.11 |

The three DNA repeat measurements for the first two rows were
75.06–87.89 and 10.71–12.66 ms. Replacing **every** address with
A1 still left a large gap. Reducing the number of distinct precedents
cannot explain the benefit of the parentheses. Using a workbook name
for the list also left the cost visible. With 32 readers and 512
entries, counting the named list took 35.89 ms versus 39.54 ms inline
(`scale`). Leaving the list in an unused IF branch took 1.05 and
1.17 ms respectively.

The [parser](../../crates/calc-fml/src/syntax/parser.rs#L306)
makes each comma join the previous result to the next operand.
The [compiler](../../crates/calc-fml/src/eval/compile.rs#L1213) emits
a union for each such node. The [union operation](../../crates/calc-fml/src/eval/refops.rs#L105)
collects the operands' areas into a fresh vector. For 1,024 entries,
the flat spelling gives 2 + 3 + … + 1,024 = **524,799** area entries
across these vectors per evaluation. Pairing gives 10 levels of
1,024 = **10,240**. These counts follow from the source. We did not instrument
allocations. [AREAS itself](../../crates/calc-func/src/catalogue/lookup.rs#L2412)
asks for the count. The repeat time for AREAS rose about 34× over
16× the list length. The quadratic copying term is only part of that time.

## Distinguishing the number of areas from the cells they contain

In `pieces`, 64 readers see 4,096 consecutive inputs. P is the
number of equal blocks. Pick and direct switch between the start
of the first and last blocks. List passes one multi-area reference
to SUM, args passes the blocks separately and range passes one
continuous reference.

| Case | DNA full | DNA restore | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: |
| direct-inline-p128 | 1.20 | 0.90 | 0.86 | 2.18 |
| pick-inline-p2 | 0.85 | 0.97 | 0.98 | 1.77 |
| pick-inline-p128 | 11.92 | 9.86 | 9.77 | 2.39 |
| areas-inline-p128 | 11.30 | 11.22 | 9.90 | 2.38 |
| range-inline-p2 | 1.49 | 1.60 | 1.64 | 2.73 |
| list-inline-p2 | 40.75 | 36.89 | 41.63 | 4.15 |
| args-inline-p2 | 39.28 | 40.04 | 42.10 | 2.04 |
| list-inline-p128 | 58.50 | 63.76 | 62.16 | 2.06 |
| args-inline-p128 | 46.10 | 45.45 | 44.23 | 2.62 |

Keeping 128 blocks and growing the total from 128 to 1,024 to 4,096
cells took 11.65, 14.13 and 9.77 ms for pick. SUM of the same list
took 17.28, 40.71 and 62.16 ms. The two-block SUM also shows the
[previously observed cost of splitting totals](AGGREGATES.md).
The `hits` and `namehits` batches separately vary the order and
overlap of two lists, including a disjoint pair checked for #NULL!.

## Four formulas and up to 67 million candidate pairs

Each name refers to M individual rows or M individual columns of a
square. Both formulas below give the same count. A space intersects
references. The first arrangement crosses rows and columns immediately.
The second finds the shared columns and shared rows first.

```text
Cross   =AREAS((ColsA RowsA) (ColsB RowsB))
Group   =AREAS((ColsA ColsB) (RowsA RowsB))
```

The `bands` batch uses four readers. In the one-cell case the two
column lists share just the first column and the two row lists
share just the first row. With full overlap all M² cells survive.

| Bands | DNA cross, one | DNA group, one | DNA cross, all | Excel cross, one | Excel group, one | Excel cross, all |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 0.29 | 0.35 | 0.33 | 2.67 | 2.33 | 2.21 |
| 16 | 0.84 | 0.37 | 0.99 | 2.93 | 4.99 | 2.72 |
| 32 | 8.12 | 0.71 | 8.21 | 14.25 | 1.84 | 13.69 |
| 48 | 36.62 | 1.07 | 38.32 | 106.38 | 1.81 | 104.69 |
| 64 | 112.91 | 1.58 | 110.75 | 227.06 | 3.75 | 256.50 |

At 64 bands with one cell in common, DNA repeat times were
112.38–134.27 ms crossed and 1.19–2.49 ms grouped. From 32 to 64,
the crossed median rose 13.9×. The [intersection loop](../../crates/calc-fml/src/eval/refops.rs#L78)
compares every area on the left with every area on the right.
Crossing produces two lists of M² areas. The last operation therefore
tests M⁴ pairs even for one surviving cell, or 4 × 64⁴ = 67,108,864
across these formulas. Grouping leaves only one area on each side of
the final operation in that case. The timings also include the cost
of evaluating four names and the earlier intersections.

The control extends to four readers at 48 bands in `overlap`.
SUM reads a sparse diagonal. For disjoint lists both engines
must produce error type 1. No summation of surviving cells can
account for that case. Excel also shows the steep growth here.
At 64 bands with one cell in common it took twice as long as DNA.

| Case | DNA full | DNA restore | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: |
| cross-one-sum | 32.74 | 35.28 | 33.35 | 98.32 |
| group-one-sum | 1.23 | 1.06 | 0.92 | 2.65 |
| cross-none-sum | 46.87 | 41.66 | 37.48 | 105.59 |
| group-none-sum | 1.25 | 1.08 | 1.10 | 3.20 |
| cross-half-size | 34.88 | 39.91 | 42.24 | 100.15 |
| group-half-size | 1.41 | 1.46 | 1.27 | 3.31 |

## Checks and reproduction

All 753 paired trials passed across 13 batches, 249 distinct settings
and 75 shapes. Two settings recur across batches. The 45 additional
four-worker replays passed too. All B results equal their row plus
A1 after every calculation and edit. DNA checked publication counts
and saved results on reopening and recalculating. Excel checked
the blank below the results. These are exact integer tests.
No navigation or general floating-point equivalence is measured.

Windows, [checkout 4974091d4](https://github.com/DnaCalc/DnaCalc/commit/4974091d491229201794352fef264aaa77b24990)
with the new scripts. Reused the SHA-256 verified
[optimized runner from 779a7e586](https://github.com/DnaCalc/DnaCalc/commit/779a7e586683c54e364334d1f3015207c8899488).
The engine, reference evaluation and growth benchmark sources matched.
The binary predates host history and real-time data changes. The tests
use three single-cell writes and no real-time feeds. One requested DNA
worker except for `four`. Excel 16.0 build 20729 reported 16 threads.

Each DNA sample uses a fresh process. Initial calculation, full
calculation, writes and saving are timed separately. Dispatch is
included in each write. Process peaks include setup, checking and
saved-file work. The Excel comparison used the same hashed inputs
opened read-only in one guarded private session. Excel timings include
COM and automatic calculation on writes. Open may include calculation.
Answer checks follow the timed calls. Excel memory was not measured.
Compare scaling within each engine. Short calls vary and these values
are observations on one machine.

Use fresh output directories. The following commands run the same
batches with an independent private Excel session per command. The
four-worker command regenerates the same fixtures.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-AreaBatch($Id,$N,$M,$Shapes){
    ./tools/scale-suite/run.ps1 -Areas -Shapes $Shapes -Readers $N -Inputs $M `
        -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/areas-$Id"
}
Invoke-AreaBatch length '16' '64,128,256,512,1024' 'direct-inline,pick-inline,areas-inline,areas-inline-k1,idle-inline,list-inline'
Invoke-AreaBatch address '16' '1024' 'list-inline-k1,list-inline-k8,list-inline-k64,list-inline-k256,first-inline-k1,first-inline,last-inline,areas-inline-k8,areas-inline-k64,areas-inline-k256,idle-inline-k1'
Invoke-AreaBatch readers '4,32,128' '256' 'direct-inline,pick-inline,areas-inline,areas-inline-k1,idle-inline'
Invoke-AreaBatch scale '32' '32,128,512' 'list-inline,list-named,areas-inline,areas-named,pick-inline,pick-named,idle-inline,idle-named'
Invoke-AreaBatch pieces '64' '128,1024,4096' 'direct-inline-p128,pick-inline-p2,pick-inline-p128,areas-inline-p128,range-inline-p2,list-inline-p2,args-inline-p2,list-inline-p128,args-inline-p128'
Invoke-AreaBatch blocks '64' '4096' 'pick-inline-p4,pick-inline-p8,pick-inline-p16,pick-inline-p32,pick-inline-p64,first-inline-p128,last-inline-p128'
Invoke-AreaBatch hits '32' '32,128,240' 'same-inline,reverse-inline,one-inline,none-inline,half-inline,edge-inline,wide-inline,count-inline,empty-inline,args-inline,list-inline'
Invoke-AreaBatch namehits '32' '32,240' 'same-named,one-named,edge-named,wide-named,none-named,count-named,empty-named'
Invoke-AreaBatch bands '4' '8,16,32,48,64' 'cross-all-size,group-all-size,left-all-size,right-all-size,cross-one-size,group-one-size'
Invoke-AreaBatch overlap '4' '16,48' 'cross-half-size,group-half-size,cross-none-size,group-none-size,cross-all-sum,group-all-sum,cross-one-sum,group-one-sum,cross-none-sum,group-none-sum'
Invoke-AreaBatch fan '8,16,32' '24' 'cross-one-size,group-one-size,cross-all-size,group-all-size'
Invoke-AreaBatch tree '16' '64,256,512,1024' 'areas-inline-tree,areas-inline-k1-tree,pick-inline-tree,list-inline-tree,idle-inline-tree'
Invoke-AreaBatch layout '32' '768' 'areas-inline,areas-inline-tree,areas-inline-k1,areas-inline-k1-tree,pick-inline,pick-inline-tree,list-inline,list-inline-tree'
./tools/scale-suite/run.ps1 -Areas -Shapes 'direct-inline,pick-inline,areas-inline,areas-inline-k1,idle-inline' -Readers '4,32,128' -Inputs '256' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/areas-four
```
