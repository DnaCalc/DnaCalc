# Histogram edits can revisit every boundary for every observation

Changing one value in a 16,384-row histogram with 16,384 boundaries
took DNA **383.94 ms** and Excel **10.58 ms**. Doubling both dimensions
increased the DNA time 3.8×. The FREQUENCY loop visits every bin for
each observation, including when the boundaries are sorted.

The alternative COUNTIF formula has a different problem. With the
same number of cells, changing from 16 distinct values to 4,096
before the edit took DNA from **21.03 to 398.59 ms** on the repeat.
On repeated data, putting each COUNTIF inside MAP lost much of the
benefit of reuse.

[Run the tests](README.md#histograms-and-bin-counts) · [Generator](histogram.ps1) · [Medians and ranges](histogram-51c463445.csv)

## One changed observation, one spill

Use 1 through 4,096 four times in column A and the ascending boundaries
1 through 4,096 in column C. The `cycle` case in the surface batch
computes the following in B1.

```excel
=SEQUENCE(4097)+FREQUENCY(A1:A16384,C1:C4096)-D1:D4097-($A$1-1)*E1:E4097+$A$1
```

Changing A1 from 1 to 2 moves one count from the first bin to the
second. D holds the initial counts, E the changes. Each output must
equal A1 plus its row. This checks all the other bins and the overflow
too. Restore 1 and repeat the edit. Here are medians for that final
write in milliseconds.

| Observations | DNA 256 bins | DNA 1,024 | DNA 4,096 | Excel 256 | Excel 1,024 | Excel 4,096 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 256 | 1.24 | 3.85 | 14.37 | 1.16 | 1.76 | 2.97 |
| 1,024 | 1.64 | 4.69 | 16.65 | 1.70 | 2.24 | 2.88 |
| 4,096 | 2.17 | 8.33 | 29.25 | 1.39 | 2.35 | 3.69 |
| 16,384 | 6.25 | 20.67 | 87.36 | 1.87 | 2.64 | 4.39 |

Adding 12,288 observations cost DNA about 4 ms with 256 bins,
12 ms with 1,024 and 58 ms with 4,096. Within each column the number
of outputs and the arithmetic surrounding FREQUENCY stay fixed.

At the largest point here DNA took 81.01 ms on full calculation,
81.40 ms on the first edit and 77.77 ms on restore. The three repeats
took 76.76–93.51 ms, with median dispatch of 0.29 ms. Changing one
boundary instead (`boundary`) took 81.35 ms on repeat. Even leaving
both FREQUENCY arguments untouched and editing only the surrounding
formula's input (`fixed`) took 83.06 ms. Excel repeats for those two
controls took 3.79 and 3.80 ms.

## Double both dimensions

In the square batch the `cycle` edit took 100.32 ms for 8,192 bins
and 8,192 observations. With twice as many observations it took
168.22 ms. With twice as many bins instead it took 215.03 ms. Doubling
both took 383.94 ms, about 3.8× the initial cost. That is close to
quadratic growth over this doubling. The largest case makes
268,435,456 visits to the inner loop in the source. Its DNA repeats
ranged from 347.25 to 469.62 ms, including median dispatch of 0.42 ms.
Excel repeats took 10.17–11.06 ms including COM. The smaller Excel
samples varied enough to make the size ratio unreliable.

A control keeps the output height and both input ranges. Set all
boundaries to 1 (`cycle-one`). Only the first and overflow counts can
be nonzero. In `compact`, take MAX of the same boundaries, run
FREQUENCY once with that single threshold and put the two counts at
opposite ends of a column of zeros.

| Bins × observations | DNA repeated 1 | DNA compact | Excel repeated 1 | Excel compact |
| --- | ---: | ---: | ---: | ---: |
| 8,192 × 8,192 | 80.26 | 33.65 | 4.67 | 6.25 |
| 8,192 × 16,384 | 137.59 | 33.89 | 4.95 | 6.25 |
| 16,384 × 8,192 | 166.94 | 68.36 | 9.92 | 12.56 |
| 16,384 × 16,384 | 284.35 | 67.90 | 7.33 | 13.09 |

With 16,384 bins the compact control barely changed as observations
doubled. At the largest size the two DNA process private peaks were
36.70 and 36.95 MiB. Excel took less time with the original formula.

## Ordering and duplicate boundaries

[frequency_counts](../../crates/calc-func/src/catalogue/statistics.rs#L974)
visits every boundary for each observation to find the smallest
qualifying one. The comparison uses the stored values and keeps the
first occurrence of a tied boundary. The nested loops run even when
the boundaries are already sorted or all equal.

For 4,096 bins and 8,192 observations the order batch took 49.20 ms
in DNA with ascending boundaries, 47.63 ms descending, 52.24 ms
alternating low and high and 46.63 ms with each boundary repeated
twice. Sorting the observations into equal runs took 49.87 ms.
Generating both arguments inside the formula and changing every
observation on edit took 76.94 ms. The corresponding Excel medians
were 3.05–5.19 ms across those six cases.

The placement batch found an important exception in Excel. For 4,096
bins and 16,384 observations starting at 1, replacing all the ascending
boundaries with 1 took Excel from 3.28 to **119.57 ms** on repeat.
DNA took 111.25 and 104.91 ms. With just 256 bins the Excel pair took
2.12 and 6.89 ms. This contrasts with cycling the observations across
the bin numbers in the square batch. Duplicate boundaries can also
be expensive in Excel when many observations equal that boundary.

Putting all but the edited observation at the last boundary or above
the last took DNA 69.43 and 73.00 ms at 4,096 × 16,384, against 111.25
ms when they matched the first. Changing a single boundary to move
all 16,384 observations together (`move`) took 92.75 ms in DNA and
4.94 ms in Excel.

## COUNTIF depends on the number of distinct observations

For these positive integers with consecutive boundaries, the counts
can also come from `COUNTIF(A1:A8192,C1:C2049)`. The last criterion
is 2,049, which no observation exceeds. For this comparison all
observations are at most 2,048. Every output and both edit states
still have independent expected counts.

In the groups batch keep 2,049 criteria, varying the cycle length K
in the data and the observation count M. Before the edit there are K
distinct values. At K = M moving the first 1 to 2 leaves K − 1 distinct
values. Repeat medians in ms follow.

| K | DNA M = 2,048 | DNA M = 8,192 | Excel M = 2,048 | Excel M = 8,192 |
| ---: | ---: | ---: | ---: | ---: |
| 4 | 7.97 | 9.50 | 21.36 | 83.63 |
| 16 | 9.41 | 9.87 | 26.22 | 82.76 |
| 64 | 11.77 | 12.51 | 23.04 | 89.31 |
| 256 | 21.43 | 21.65 | 29.25 | 98.64 |
| 1,024 | 54.82 | 55.98 | 31.18 | 112.43 |
| 2,048 | 108.71 | 107.55 | 36.46 | 125.20 |

For the same K, quadrupling M had little effect in DNA. Excel's
time increased considerably. At M = 8,192 and K = 4 the DNA samples
were 9.50–10.45 ms. At K = 2,048 they were 95.95–109.94 ms. FREQUENCY
was comparatively insensitive to this change, at 26.90 and 28.48 ms.

The [conditional function loop](../../crates/calc-func/src/catalogue/conditional.rs#L191)
calls the kernel per criterion. [COUNTIF](../../crates/calc-func/src/catalogue/conditional.rs#L236)
can reuse cells already read. [rows_from_kept](../../crates/calc-func/src/catalogue/conditional.rs#L617)
then tests each distinct value group for that criterion. The reuse
helps on repeated data. With many different numbers it can still
mean roughly one test per criterion per distinct value. This case
uses numeric equality throughout, unlike the earlier
[wildcard and inequality tests](CRITERIA.md).

With **4,096 observations fixed**, increase the number of bins and
the cycle length together from 1,024 to 2,048 to 4,096. DNA repeat
medians in the large batch rose from 27.75 to 110.65 to 398.59 ms,
14.4× for 4× as many bins. Keeping K at 16 gave 5.74, 9.63 and
21.03 ms. Excel went from 35.91 to 108.29 ms in the first series
and from 27.87 to 84.47 ms in the second. The two largest DNA cases
had similar private peaks of 12.42 and 12.96 MiB. FREQUENCY took
30.03 and 34.45 ms respectively at that size.

The density batch also varies both axes at smaller sizes. Timing
noise matters here. For example the DNA 2,048 × 2,048 COUNTIF repeat
median was 222.44 ms in density and 108.71 ms in groups. Compare
controls within a batch and use the ranges in the CSV.

## Wrapping COUNTIF in MAP removes the advantage on repeated data

In the methods batch each spill has 2,049 outputs over 2,048
observations. Keep the bins and all the arithmetic around the counts
unchanged. In the cycle there is initially one observation per bin.
In the concentrated case they all start in the first bin. Each edit
moves just one observation. Repeat medians are in ms.

| Method | DNA cycle | DNA concentrated | Excel cycle | Excel concentrated |
| --- | ---: | ---: | ---: | ---: |
| FREQUENCY | 12.91 | 14.01 | 1.93 | 2.10 |
| COUNTIF with criteria range | 100.17 | 8.62 | 33.61 | 22.25 |
| COUNTIFS | 104.81 | 7.96 | 36.44 | 21.87 |
| COUNTIF with SEQUENCE | 101.08 | 7.41 | 31.48 | 23.36 |
| COUNTIF with criteria + 0 | 103.93 | 7.88 | 27.14 | 24.48 |
| SUMIF divided by criterion | 105.23 | 9.58 | 33.72 | 22.17 |
| COUNTIF in MAP | 292.58 | 293.67 | 34.25 | 22.46 |

Here the core expressions for the second and last rows are
`COUNTIF(A1:A2048,C1:C2049)` and
`MAP(C1:C2049,LAMBDA(key,COUNTIF(A1:A2048,key)))`.
For the concentrated data this change cost DNA about 34× on the
repeat. Excel's medians were within 1% of each other.

The [array of criteria](../../crates/calc-func/src/catalogue/conditional.rs#L163)
gets a temporary list of ranges that the other positions in the same
call can [reuse](../../crates/calc-func/src/catalogue/conditional.rs#L819).
A scalar COUNTIF inside MAP takes a separate call each time. The
[recalculation path](../../crates/calc-engine/src/recalc.rs#L10510)
marks a spill as having its own view of cells. That flag
[prevents sharing](../../crates/calc-engine/src/read.rs#L1863)
through the workbook reader even though the input here is an ordinary
column of numbers outside the spill. This is a source explanation
consistent with the results. The tests do not count cache hits.

## Reproduction and limits

Windows, one requested DNA worker, Excel 16.0 build 20729 reporting
16 calculation threads. Reused the verified optimized native
[perf build](https://github.com/DnaCalc/DnaCalc/commit/a7b7431a844227367dad3d08ea6b8e28ea4beee8)
at [checkout 51c463445](https://github.com/DnaCalc/DnaCalc/commit/51c46344516bc0f253d9af467a2a4e37beea8a78).
The statistics and conditional functions and benchmark worker were
unchanged. These tests have no what-if tables or blank arguments.

Across the eight completed batches all results passed in both engines for 624 paired trials covering
196 distinct configurations. The generator computes the expected
counts separately. An independent check sorted the boundaries with
their original positions and used binary search to verify every
generated count. Both engines checked the full spill outside each timed
phase. DNA also checked the published anchor count, saved results and
recalculation after reopening. Excel checked the next cell below B.

Times are medians of three trials per point on a shared machine. Each
batch used one guarded private Excel session, opening the same files
as DNA. Excel edits include COM. DNA edits include dispatch,
calculation and publication. Times include the formula arithmetic
around the counts. The CSV separates open, first calculation or Excel
warmup, full, each edit, DNA dispatch, save and process peaks. Excel
can calculate during open. DNA memory peaks include import, checks
and saved-file work. File generation is separate. These tests have
no navigation or Excel memory measurements.

Two further private Excel sessions failed during startup before loading
any fixtures. Those follow-ups are excluded. Neither failure is
evidence of a calculation error.

Run in PowerShell 7 at the repository root with new output folders.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-HistogramBatch($Batch,$Bins,$Inputs,$Shapes) {
    ./tools/scale-suite/run.ps1 -Histogram -Bins $Bins -Inputs $Inputs -Shapes $Shapes -Runs 3 -PrivateMiB 768 -Excel -Out "target/histogram-$Batch"
}
Invoke-HistogramBatch surface '256,1024,4096' '256,1024,4096,16384' 'cycle,boundary,fixed'
Invoke-HistogramBatch order '128,1024,4096' '8192' 'cycle,cycle-down,cycle-zigzag,cycle-pairs,cycle-one,compact,generated,sorted'
Invoke-HistogramBatch density '128,512,2048' '128,512,2048' 'cycle,count,cycle-k16,count-k16,first,count-first'
Invoke-HistogramBatch groups '2048' '2048,8192' 'count-first,count-k4,count-k16,count-k64,count-k256,count-k1024,count,cycle-k4,cycle'
Invoke-HistogramBatch methods '256,2048' '2048' 'cycle,count,counts,sequence,array,map,sum,first,count-first,counts-first,sequence-first,array-first,map-first,sum-first'
Invoke-HistogramBatch placement '256,4096' '16384' 'first,first-down,first-one,last,last-down,above,above-down,cycle,move'
Invoke-HistogramBatch square '8192,16384' '8192,16384' 'cycle,cycle-one,compact'
Invoke-HistogramBatch large '1024,2048,4096' '4096' 'count,count-k16,count-k256,count-k1024,cycle,cycle-k16'
```
