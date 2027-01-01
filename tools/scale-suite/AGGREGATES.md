# Repeated aggregates and sparse references

[Suite instructions](README.md#repeated-totals-and-reference-placement) · [Measurements](aggregate-68d3e9c28.csv)

The four batches below cover 102 configurations and 306 paired runs.
Both engines returned the expected values throughout. DNA also passed the
save, cache and recalculation checks. These tests target two different
sources of repeated work, sharing totals and looking for nested subtotals.

## One more argument changes how repeated totals scale

A workbook with 2,048 copies of SUM over the same 2,048 cells took **27 ms**
to recalculate in DNA. Adding a zero argument to each SUM increased that to
**893 ms**. All results were identical. AVERAGE showed a similar step when
given an extra 1, the same as every cell in this experiment.

Median full calculation in ms, with the number of readers equal to the
number of input cells. R is the same absolute range for every reader.

| Expression | DNA 128 | DNA 512 | DNA 2,048 | Excel 2,048 |
| --- | ---: | ---: | ---: | ---: |
| SUM(R) | 1.73 | 6.44 | 26.63 | 7.73 |
| SUM(R,0) | 5.87 | 99.93 | 892.51 | 6.93 |
| AVERAGE(R) | 2.10 | 4.86 | 18.48 | 8.71 |
| AVERAGE(R,1) | 5.58 | 59.70 | 997.28 | 7.32 |

* With 2,048 readers held fixed, growing R from 128 to 2,048 cells took
  SUM from 21 to 27 ms and SUM with zero from 86 to 893 ms. At fixed
  R of 2,048 cells, increasing readers from 128 to 2,048 took SUM with
  zero from 51 to 893 ms. The cost appears to grow with the product of
  the two sizes. These observations do not prove an asymptotic bound.
* Every formula also reads A1. Changing just A1 left R untouched. The same
  four DNA cases at 2,048 × 2,048 took 27, 861, 24 and 996 ms for that edit.
  In Excel the four edit medians ranged from 9 to 18 ms including COM.
* At that size the slowest single-argument DNA full calculation in any
  repetition was 64.03 ms. The fastest two-argument one was 752.92 ms.

[SUM](../../crates/calc-func/src/catalogue/aggregate.rs#L102) and
[AVERAGE](../../crates/calc-func/src/catalogue/aggregate.rs#L292) consult a
[shared total](../../crates/calc-engine/src/lines.rs#L69) only when
[one_area](../../crates/calc-func/src/catalogue/aggregate.rs#L151) recognizes
a single reference argument with one area. A second argument disqualifies
these calls. This distinction matters for ordinary formulas such as
`SUM(range,adjustment)`. The integer examples do not establish that regrouping
arguments or changing addition order is safe for general Excel values.

### Which other forms lose reuse?

For 1,024 readers, lengthen the range 16× without changing who reads it.
Median DNA full calculation in ms.

| Expression | 256 inputs | 4,096 inputs |
| --- | ---: | ---: |
| SUM(R) with A1 added outside | 7.44 | 7.93 |
| SUM(0,R) | 53.90 | 662.6 |
| SUM(R,A1) | 54.86 | 728.4 |
| SUM(A1,R) | 46.79 | 678.3 |
| SUM(first half,second half) | 52.28 | 652.2 |
| SUM of a range built with INDIRECT | 16.28 | 14.77 |
| SUM of a range built with OFFSET | 17.02 | 15.35 |
| SUM of a range built with INDEX | 10.56 | 13.61 |

Even a literal zero in front was enough. Constructing a single reference
at run time retained the much flatter scaling. The same sweep included
non-SUM controls. At 4,096 inputs COUNT took 27 ms and MAX 57 ms, while
AVERAGEA took 643.5 ms and SUMIF with a fixed criterion took 672 ms.
Those last two are further candidates for repeated work. The experiment
does not establish a common implementation cause.

Excel's full medians for the five SUM forms in the upper part of that
table ranged from 5.67 to 8.27 ms at 4,096 inputs. INDIRECT was the
slowest of these Excel variants at 53.4 ms. The fast DNA control is
not a recommendation to rewrite workbooks with INDIRECT.

## SUBTOTAL slows down when unrelated formulas share row numbers

In this separate test B1:B4096 holds formulas. C1:C4096 and C4097:C8192
each contain a 1 at each end and nothing in between. Each pair of workbooks
has **both** copies and changes only the address each B formula reads.
No reference includes column B. No rows are hidden or filtered. All
4,096 formulas read the same range, add A1 and their row number, and
subtract 2. Medians are in ms.

| Operation | DNA full, same rows | DNA full, below | DNA A1 edit, same rows | DNA A1 edit, below |
| --- | ---: | ---: | ---: | ---: |
| SUBTOTAL(9,R) | 230 | 68 | 266 | 69 |
| SUBTOTAL(109,R) | 268 | 86 | 249 | 81 |
| AGGREGATE(9,0,R) | 250 | 68 | 261 | 75 |
| AGGREGATE(9,4,R) | 82 | 71 | 85 | 83 |
| SUM(R) | 47 | 66 | 60 | 74 |

At fixed range length 4,096, raising the number of SUBTOTAL(9) readers
from 256 to 4,096 increased full time from 5.03 to 230 ms in the same
rows and from 4.64 to 68 ms below them.

The [nested subtotal check](../../crates/calc-engine/src/read.rs#L3131)
ranges over [keys ordered by sheet, row, then column](../../crates/calc-value/src/grid.rs#L55)
and filters those keys to the rectangle afterwards. For C1:C4096, B2
through B4096 fall between the endpoints in that order. The loop can
therefore inspect 4,095 irrelevant B cells per formula, or 16,773,120
candidates for a full pass, even though none is inside C. The lower
reference has no such candidates. The [AGGREGATE options](../../crates/calc-func/src/catalogue/subtotal.rs#L345)
supply a useful control. Option 0 requests nested exclusions, while
option 4 skips them. This is a source-based explanation of the scaling.
The timings do not count the internal visits directly.

A separate sweep held **8,192 readers** fixed. At input spans of 256,
2,048 and 8,192 rows, median SUBTOTAL(9) full times were 154, 388 and
787 ms for the aligned range and 121, 159 and 140 ms below. The aligned
AGGREGATE option 4 medians were 119, 124 and 144 ms. Only two input
cells held values at every span. The largest aligned SUBTOTAL case was
noisy, with full times of 720, 787 and 4,472 ms. Even its fastest repetition
exceeded the slowest lower-range control.

Excel's 4,096-reader full medians for both SUBTOTAL selectors and
AGGREGATE option 0 were between 2.17 and 3.78 ms across both placements.
Their edit medians were higher on the aligned ranges. The data support a
large DNA effect without ruling out a smaller placement effect in Excel.
At 8,192 readers and 8,192 rows Excel took 8.17 ms aligned and 5.74 ms
below for SUBTOTAL(9) full calculation. Excel's edits were variable, with
the below case slower at that size.

## Reproduction and limits

The measured optimized Windows executable came from the first scale-suite
build, with [engine revision 68d3e9c28](https://github.com/DnaCalc/DnaCalc/commit/68d3e9c28207c9ec1c0960e315e6f7d79222f58f).
The test checkout was c973b72f8. The engine, formula evaluator and function
sources were unchanged between those revisions. Host changes concerned
copy and Solver. The runner SHA-256 was
`306de7701892528324b5012f5d0d951488ffffd4d2b42cc59320975b58a13b89`.
DNA used one worker. Excel 16.0 build 20729 reported 16 calculation threads.
Compare trends and adjacent controls. Excel timings include COM and say
little about small differences or Excel's internal algorithms.

```powershell
cargo build --locked --profile perf -p xtask-harness
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Aggregate -Shapes 'sum,zero,average,extra-one' -Readers '128,512,2048' -Inputs '128,512,2048' -Runs 3 -Excel -Out target/aggregate-matrix
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Aggregate -Shapes 'sum,leading-zero,inside,leading-input,split,averagea,count,max,sumif,indirect,offset,index' -Readers 1024 -Inputs '256,4096' -Runs 3 -Excel -Out target/aggregate-variants
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Aggregate -Shapes 'subtotal9-aligned,subtotal9-below,subtotal109-aligned,subtotal109-below,aggregate0-aligned,aggregate0-below,aggregate4-aligned,aggregate4-below,sparse-aligned,sparse-below' -Readers '256,1024,4096' -Inputs 4096 -Runs 3 -Excel -Out target/aggregate-sparse
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Aggregate -Shapes 'subtotal9-aligned,subtotal9-below,aggregate4-aligned,aggregate4-below' -Readers 8192 -Inputs '256,2048,8192' -Runs 3 -Excel -Out target/aggregate-overlap
```

The CSV gives medians in microseconds with observed minimum and maximum for
full calculation and the edit. Workbook generation and result checks are
outside those timings. Each sample is a fresh DNA process. Each batch uses
a fresh private Excel session. Both engines read the same generated files.
Opening includes different work in each engine. Save is DNA only.
