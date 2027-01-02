# Repeated sorting inside one spill

With 512 requests against 8,193 shuffled numbers, a single SMALL
formula took **640.70 ms** to update in DNA. Sorting once and indexing
the result took **10.51 ms**. Both formulas return exactly the same
512 numbers. Excel showed a similar pattern at **474.80 and 9.46 ms**.
The clearer difference between engines was RANK. DNA took 308.67 ms
on the same list of queries, while Excel took 55.09 ms.

[Run the cases](README.md#order-statistics-in-a-spill) · [Generator](order.ps1) · [Medians and sample ranges](order-779a7e586.csv)

## Move the requested positions by one

Column C contains the integers 1 through 8,193 in a repeatable
permutation. Column D holds the same values already sorted. A1 starts
at 1. Put one of these formulas in B1, then change A1 to 2, restore 1
and change to 2 again.

```excel
=SMALL($C$1:$C$8193,SEQUENCE(512)+$A$1-1)+1
=INDEX(SORT($C$1:$C$8193),SEQUENCE(512)+$A$1-1)+1
=INDEX($D$1:$D$8193,SEQUENCE(512)+$A$1-1)+1
```

The initial spill asks for positions 1–512, the next for 2–513.
The extra one makes the answer in row i equal i + A1. The surface
batch uses the same list for all seven methods. For LARGE it subtracts
the selected number from 8,194. Rank and percentile formulas give
the same answers because these inputs are consecutive distinct integers.

| Method | DNA full ms | DNA repeat ms | Excel full ms | Excel repeat ms | DNA peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| SMALL | 781.59 | 640.70 | 441.46 | 474.80 | 11.26 |
| LARGE | 754.00 | 677.11 | 442.13 | 435.85 | 10.59 |
| PERCENTILE | 403.12 | 364.98 | 404.88 | 403.94 | 9.52 |
| AGGREGATE (15) | 566.56 | 418.23 | 431.19 | 407.59 | 10.29 |
| RANK | 400.93 | 308.67 | 59.53 | 55.09 | 10.80 |
| INDEX of SORT | 12.02 | 10.51 | 9.53 | 9.46 | 9.36 |
| INDEX of sorted D | 2.18 | 2.56 | 1.72 | 1.81 | 9.54 |

Even the fastest repeat with SMALL in DNA (546.61 ms) took over
40 times the slowest with a single SORT (12.30 ms). Median dispatch
was 0.16 ms for both. The extra cost appears during calculation and
also affects a full recalculation.

## Vary each dimension

Repeat edits in ms from the surface batch.

| Queries × inputs | DNA SMALL | DNA INDEX of SORT | Excel SMALL | Excel INDEX of SORT |
| --- | ---: | ---: | ---: | ---: |
| 8 × 8,193 | 11.89 | 4.99 | 5.14 | 8.84 |
| 32 × 8,193 | 47.56 | 5.45 | 18.36 | 9.88 |
| 128 × 8,193 | 193.27 | 6.33 | 102.86 | 9.09 |
| 512 × 8,193 | 640.70 | 10.51 | 474.80 | 9.46 |
| 512 × 2,049 | 136.46 | 4.34 | 110.07 | 3.54 |
| 512 × 513 | 28.35 | 2.05 | 25.74 | 1.73 |
| 128 × 2,049 | 41.56 | 3.06 | 23.01 | 2.74 |

Quadrupling both dimensions from 128 × 2,049 to 512 × 8,193
increased the SMALL time about 15× in DNA and 21× in Excel. Both
engines paid for the number of requested positions as well as the
size of the input. The sorted D control measures selecting and publishing
the same number of answers with no sort.

## Repeat a single request

The repeat batch uses 128 requests and 4,097 inputs. Head, middle
and tail repeat one position across all 128 elements. Cycle alternates
two positions. Once computes the first position just once and adds
row offsets. Every variant still checks all 128 changed answers.
The table shows median repeat edits in ms.

| 128 positions | DNA SMALL | DNA PERCENTILE | Excel SMALL | Excel PERCENTILE |
| --- | ---: | ---: | ---: | ---: |
| vector | 98.06 | 42.94 | 48.55 | 50.22 |
| head | 84.54 | 38.17 | 15.87 | 17.08 |
| middle | 100.86 | 44.71 | 70.54 | 75.55 |
| tail | 88.41 | 46.47 | 14.26 | 15.20 |
| cycle | 81.56 | 44.97 | 24.58 | 26.84 |
| once | 1.21 | 0.97 | 1.90 | 1.36 |

Repeating an identical request in the vector still took 84.54 ms
with SMALL in DNA, versus 1.21 ms for the single request. Excel also
benefited from asking once, but the position of the repeated key
mattered more there. Moving from a tail request to a middle request
raised Excel's median from 14.26 to 70.54 ms. In DNA it rose from
88.41 to 100.86 ms. These are observations about timings only.

## Change the data and the formula layout

For 128 requests and 2,049 values, compare a reference, the same
values plus zero, shifting every value by A1, and changing only
the minimum in A1. In the last case the minimum itself must update
for B1 to be correct. The source and form batches repeat the reference
control before comparing one vector, MAP and separate formulas.

| Variant | DNA SMALL | DNA PERCENTILE | Excel SMALL | Excel PERCENTILE |
| --- | ---: | ---: | ---: | ---: |
| source / vector | 49.72 | 20.68 | 21.18 | 25.53 |
| source / array | 33.18 | 11.72 | 18.21 | 23.89 |
| source / shift | 38.00 | 12.85 | 20.62 | 22.03 |
| source / edit | 47.45 | 21.52 | 21.49 | 25.65 |
| form / vector | 50.12 | 21.98 | 21.54 | 23.56 |
| form / cells | 57.50 | 11.19 | 3.69 | 3.52 |
| form / map | 56.52 | 20.54 | 23.73 | 22.12 |

### Give DNA four workers

Replay the form batch using the exact same files and four requested
workers. The numbers below are DNA repeat edits in ms. The numbers
in the headings indicate the requested worker count.

| Function | Vector 1 | Vector 4 | MAP 1 | MAP 4 | Cells 1 | Cells 4 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| SMALL | 50.12 | 50.46 | 56.52 | 50.46 | 57.50 | 36.99 |
| LARGE | 48.72 | 42.73 | 61.88 | 63.28 | 48.40 | 39.81 |
| RANK | 32.43 | 32.41 | 33.68 | 37.08 | 21.92 | 13.06 |
| PERCENTILE | 21.98 | 18.54 | 20.54 | 19.83 | 11.19 | 11.84 |
| AGGREGATE (15) | 45.41 | 39.55 | 47.20 | 46.04 | 45.80 | 51.03 |
| INDEX of sorted D | 0.68 | 0.71 | 1.11 | 1.09 | 1.74 | 1.13 |

With SMALL in separate cells the median fell from 57.50 to 36.99 ms.
The one-spill version stayed near 50 ms. RANK was similar, falling
from 21.92 to 13.06 ms for separate formulas and remaining near
32 ms in a spill. This is a limited worker-count comparison on a
shared machine. It does not establish how many cores were busy.

## Compare three rank functions

In the ranks batch each query is a number to rank, with ascending
order and no ties. As a control, sort the list once and find the
position of each query with exact binary search. For 512 queries
the two formulas below have identical answers on these inputs.

```excel
=RANK(SEQUENCE(512)+$A$1-1,$C$1:$C$8193,1)+1
=XMATCH(SEQUENCE(512)+$A$1-1,SORT($C$1:$C$8193),0,2)+1
```

Median repeat edits in ms for 16, 128 and 512 queries over 8,193 inputs.

| Method | DNA 16 | DNA 128 | DNA 512 | Excel 16 | Excel 128 | Excel 512 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| RANK | 16.14 | 133.47 | 321.41 | 2.85 | 18.35 | 58.78 |
| RANK.EQ | 14.52 | 135.17 | 335.88 | 3.44 | 16.45 | 62.41 |
| RANK.AVG | 14.87 | 114.97 | 301.56 | 3.14 | 15.44 | 55.72 |
| XMATCH of SORT | 5.52 | 5.98 | 12.31 | 9.23 | 8.29 | 8.11 |

The rank functions all show a larger penalty for asking for 512
positions in DNA than the binary control. In the hits batch even
256 copies of the same first-position question over 4,097 values
cost 123.71 ms with DNA RANK and 6.17 ms with the binary control.
Excel took 17.79 and 4.88 ms. Computing that rank once and adding row
offsets cost 1.82 ms in DNA and 1.90 ms in Excel.

## When sorting once helps

* With 32,769 inputs but just **two** requests, SMALL beat SORT
  followed by INDEX in both engines. With 32 requests, DNA took
  234.73 ms for SMALL and 29.82 ms for SORT with INDEX. Excel
  took 89.72 and 30.71 ms respectively.
* Ordering the 4,097 inputs in advance reduced DNA's SMALL time at
  128 requests from 102.94 to 62.32 ms. Exchanging every adjacent
  pair raised it to 98.37 ms. Excel took 48.94, 37.87 and 40.10 ms.
* Moving SORT inside MAP repeats the work. At 128 queries over 1,025
  inputs this took 64.29 ms in DNA and 73.78 ms in Excel. Binding the
  sorted list with LET outside MAP took 2.13 and 4.40 ms respectively.

## Why the cost grows

[Array evaluation](../../crates/calc-fml/src/eval/run.rs#L3013)
applies a scalar function across the requested positions. In
[SMALL and LARGE](../../crates/calc-func/src/catalogue/statistics.rs#L101)
each call collects values, sorts the collection and then selects
one position. [The percentile functions](../../crates/calc-func/src/ported/percentile_common.rs#L2)
also sort the values they receive. With N positions over M shuffled
values this can mean N sorts of M values. The [RANK path](../../crates/calc-func/src/catalogue/statistics.rs#L128)
collects values per request too, but its normal numeric path compares
the requested value with the list
[in two passes](../../crates/calc-func/src/ported/rank_common.rs#L68). [SORT](../../crates/calc-func/src/catalogue/arrays.rs#L685)
can order the list once for all the INDEX requests.

The measurements describe these inputs. Sorting the raw data and
indexing it is only an equivalent control here. Text, errors, blanks,
duplicates and interpolated percentiles require their own checks.

## Measurement and reproduction

Eleven batches with 234 distinct settings and 747 paired trials,
plus 54 DNA replays with four workers.
Medians of three trials per point, including repeats of some controls
in separate batches. The Windows `perf` harness was rebuilt from
`779a7e586` with one DNA calculation worker requested. Executable SHA-256
`ACC9E98F8A8E289BC59A373699E80B62F8F3AF9E0A111535E1480CC065FF3CE1`.
Excel 16.0 build 20729 reported 16 threads. Two guarded private
Excel sessions read byte-identical copies of the native fixtures, one
for the original nine batches and one for the two RANK follow-ups.
The commands below use a fresh session per paired batch.

Both engines checked every output after each calculation. DNA also
checked publication counts, save and reopen. Excel checked the first
blank below the results. A separate pass verified hashes, worksheet
XML, formulas, permutations, expected values and the published medians.

Generation and result checks are outside calculation times. The CSV
separates open, first calculation or Excel warmup, full, edits, DNA
dispatch, save and process memory. Excel open may include calculation.
Edits include calculation and publication, plus COM for Excel.
Compare trends within each engine given the different call boundaries
and thread settings. DNA peak private memory includes import, checks
and save. Excel memory and navigation were outside this test.

Use PowerShell 7 at the repository root and fresh output folders.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-OrderBatch($Batch,$Readers,$Inputs,$Shapes) {
    ./tools/scale-suite/run.ps1 -OrderStats -Readers $Readers -Inputs $Inputs -Shapes $Shapes -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/order-$Batch"
}
Invoke-OrderBatch surface '8,32,128,512' '513,2049,8193' 'small-shuffled-vector,large-shuffled-vector,rank-shuffled-vector,percent-shuffled-vector,aggregate-shuffled-vector,sort-shuffled-vector,index-shuffled-vector'
Invoke-OrderBatch square '256,512,1024' '1025' 'small-shuffled-vector,large-shuffled-vector,percent-shuffled-vector,sort-shuffled-vector,index-shuffled-vector,aggregate-shuffled-vector'
Invoke-OrderBatch order '128' '4097' 'small-ascending-vector,small-descending-vector,small-swap-vector,small-rotate-vector,small-pairs-vector,small-shuffled-vector,percent-ascending-vector,percent-descending-vector,percent-swap-vector,percent-rotate-vector,percent-pairs-vector,percent-shuffled-vector,sort-ascending-vector,sort-descending-vector,sort-swap-vector,sort-rotate-vector,sort-pairs-vector,sort-shuffled-vector'
Invoke-OrderBatch repeat '128' '4097' 'small-shuffled-head,small-shuffled-middle,small-shuffled-tail,small-shuffled-cycle,small-shuffled-once,small-shuffled-vector,large-shuffled-head,large-shuffled-middle,large-shuffled-tail,large-shuffled-cycle,large-shuffled-once,large-shuffled-vector,percent-shuffled-head,percent-shuffled-middle,percent-shuffled-tail,percent-shuffled-cycle,percent-shuffled-once,percent-shuffled-vector,rank-shuffled-head,rank-shuffled-middle,rank-shuffled-tail,rank-shuffled-cycle,rank-shuffled-once,rank-shuffled-vector,aggregate-shuffled-head,aggregate-shuffled-middle,aggregate-shuffled-tail,aggregate-shuffled-cycle,aggregate-shuffled-once,aggregate-shuffled-vector'
Invoke-OrderBatch source '128' '2049' 'small-shuffled-array,small-shuffled-shift,small-shuffled-edit,small-shuffled-vector,large-shuffled-array,large-shuffled-shift,large-shuffled-edit,large-shuffled-vector,percent-shuffled-array,percent-shuffled-shift,percent-shuffled-edit,percent-shuffled-vector,aggregate-shuffled-array,aggregate-shuffled-shift,aggregate-shuffled-edit,aggregate-shuffled-vector,sort-shuffled-array,sort-shuffled-shift,sort-shuffled-edit,sort-shuffled-vector'
Invoke-OrderBatch form '128' '2049' 'small-shuffled-vector,small-shuffled-map,small-shuffled-cells,large-shuffled-vector,large-shuffled-map,large-shuffled-cells,percent-shuffled-vector,percent-shuffled-map,percent-shuffled-cells,rank-shuffled-vector,rank-shuffled-map,rank-shuffled-cells,aggregate-shuffled-vector,aggregate-shuffled-map,aggregate-shuffled-cells,index-shuffled-vector,index-shuffled-map,index-shuffled-cells'
Invoke-OrderBatch cache '8,32,128' '1025' 'sort-shuffled-map,sort-shuffled-cached,sort-shuffled-vector'
Invoke-OrderBatch exclusive '32,128' '4095' 'exclusive-shuffled-vector,exclusive-shuffled-edit,small-shuffled-vector,small-shuffled-edit'
Invoke-OrderBatch long '2,8,32' '32769' 'small-shuffled-vector,sort-shuffled-vector,index-shuffled-vector,percent-shuffled-vector'
Invoke-OrderBatch ranks '16,128,512' '1025,8193' 'rank-shuffled-vector,equal-shuffled-vector,average-shuffled-vector,binary-shuffled-vector'
Invoke-OrderBatch hits '256' '4097' 'rank-shuffled-head,rank-shuffled-tail,rank-shuffled-once,rank-shuffled-cycle,binary-shuffled-head,binary-shuffled-tail,binary-shuffled-once,binary-shuffled-cycle'
./tools/scale-suite/run.ps1 -OrderStats -Shapes 'small-shuffled-vector,small-shuffled-map,small-shuffled-cells,large-shuffled-vector,large-shuffled-map,large-shuffled-cells,percent-shuffled-vector,percent-shuffled-map,percent-shuffled-cells,rank-shuffled-vector,rank-shuffled-map,rank-shuffled-cells,aggregate-shuffled-vector,aggregate-shuffled-map,aggregate-shuffled-cells,index-shuffled-vector,index-shuffled-map,index-shuffled-cells' -Readers '128' -Inputs '2049' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/order-four
```
