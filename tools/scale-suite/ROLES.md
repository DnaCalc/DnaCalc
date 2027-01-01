# One-cell arrays can build a separate lookup index for each formula

Swapping the two MATCH terms in a sum changed DNA's peak private
memory from **176.0 to 23.9 MiB**. The two formulas searched the same
32,768 numbers, returned the same result and were each copied into
just 64 cells. An ordinary formula used **23.6 MiB** even in the
expensive order.

The common condition across searches, sums and conditional aggregates
is how the workbook stores a formula that returns one value. Giving
it a one-cell array reference can turn a shared range read into work
that grows with both reader count and range length.

[Run the tests](README.md#shared-ranges-in-single-cell-arrays) · [Generator](roles.ps1) · [Medians and ranges](roles-14122ed4d.csv)

## Swap the addends

Fill C with the integers 1 through 32,768 and put this formula in
B1 through B64. A1 changes from 1 to 2, back to 1, then to 2 again.

```excel
=MATCH(1,$C$1:$C$32768,0)+MATCH(32768,$C$1:$C$32768,0)-32769+$A$1+ROW()
```

In `twice` the first lookup hits the first row and the second hits
the last. In `reverse` only the order changes. In `plain` the formula
uses an ordinary `<f>` tag. In `marked` each B cell has `cm="1"` and
its own one-cell array reference such as `<f t="array" ref="B1">`.
All books include the same dynamic array metadata part.

| Storage and order | DNA full ms | DNA repeat ms | Excel full ms | Excel repeat ms | DNA peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| twice-plain | 8.83 | 9.59 | 6.65 | 6.26 | 23.55 |
| reverse-plain | 12.28 | 12.19 | 4.59 | 4.96 | 23.31 |
| twice-marked | 541.56 | 522.47 | 5.10 | 5.90 | 176.00 |
| reverse-marked | 135.81 | 111.04 | 5.95 | 4.98 | 23.86 |

These are medians from the wide batch. Excel repeated the edit in
about 5–6 ms in all four cases. DNA took 522.47 ms for the costly
order and 111.04 ms with the terms reversed. Even before save and reopen,
the DNA process peak rose from 22.94 to 174.30 MiB during the initial
calculation of `twice-marked`. With the terms reversed it stayed at
22.96 MiB. Dispatch for the repeated edit took 0.26 ms in both orders.

* With 4,096 inputs, raising the reader count from 16 to 64 to 256
  took the peak through first calculation from 9.14 to 24.77 to
  87.08 MiB. With 256 readers and 256, 1,024 and 4,096 inputs the
  same peaks were 8.40, 24.13 and 87.08 MiB.
* The index batch had variable timings. A separate recheck at
  256 × 4,096 reached 88.84 MiB over the process lifetime for
  `twice-marked`, 9.75 for `reverse-marked` and 6.33 with just
  the last-row MATCH. The recheck put the reversed case first.
* At 128 readers over 4,096 rows, hold the search hits at 1 and
  4,096 and change just one intervening 1 to a new integer. The
  initial peak steps up at several distinct-key counts. The table
  shows peaks through first calculation in MiB, from the keys batch.

| Distinct keys before → after | First hit then last | Last hit then first | Ordinary formula, first then last |
| --- | ---: | ---: | ---: |
| 896 → 897 | 8.95 → 14.18 | — | — |
| 1,792 → 1,793 | 14.16 → 24.77 | 6.32 → 6.29 | 5.59 → 5.56 |
| 3,584 → 3,585 | 24.71 → 45.59 | — | — |

## Make the second lookup move

This variation makes a wrong or stale search position visible in
the result. It uses 128 formulas and 8,192 distinct keys.

```excel
=MATCH(1,$C$1:$C$8192,0)+(MATCH(IF($A$1=1,1,8192),$C$1:$C$8192,0)-1)/8191+ROW()
```

The moving MATCH in `jump` hits the first row initially and the last
after the edit. In `lead` that term comes first. In `back` it comes
second and moves the other way, with the arithmetic adjusted to
preserve the same answer.

| Formula | DNA full ms | DNA edit ms | DNA restore ms | DNA repeat ms | Excel edit ms | Excel restore ms | Excel repeat ms | DNA peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| jump-plain | 1.46 | 3.34 | 1.43 | 3.26 | 10.58 | 1.81 | 8.25 | 9.62 |
| jump-marked | 12.44 | 210.82 | 11.54 | 212.20 | 8.83 | 1.38 | 8.15 | 89.71 |
| lead-marked | 9.34 | 65.35 | 9.51 | 71.72 | 10.81 | 1.23 | 9.77 | 9.75 |
| back-marked | 186.80 | 10.30 | 202.00 | 9.08 | 2.67 | 9.03 | 1.79 | 88.37 |

The expensive phase follows the last-row hit. A full calculation
alone misses most of the cost in `jump-marked`. Its peak through
first calculation was 7.72 MiB. The process later reached 89.71 MiB.
For `back-marked` it had already reached 88.07 MiB at first calculation.

## Same SUM text, different range reuse

With 256 copies of `=SUM($A$1:$A$4096)-4095+ROW()`, changing just
the formula storage raised the DNA repeat edit from 2.65 to 199.76 ms.
The full calculation rose from 2.35 to 208.65 ms. The sum reads all
ones except for the edited A1. The surface batch varies each axis. The table shows repeat edits.

| Readers × inputs | DNA plain ms | DNA marked ms | Excel plain ms | Excel marked ms |
| --- | ---: | ---: | ---: | ---: |
| 16 × 4,096 | 1.01 | 12.96 | 1.45 | 1.71 |
| 64 × 4,096 | 1.51 | 51.38 | 2.12 | 1.78 |
| 256 × 4,096 | 2.65 | 199.76 | 3.04 | 3.21 |
| 256 × 128 | 1.73 | 8.77 | 1.11 | 1.94 |
| 256 × 1,024 | 2.01 | 50.47 | 1.57 | 1.88 |
| 64 × 1,024 | 0.84 | 12.78 | 1.12 | 2.04 |

Quadrupling both dimensions from 64 × 1,024 to 256 × 4,096
increased the marked repeat from 12.78 to 199.76 ms, a 15.6× change.
Excel went from 2.04 to 3.21 ms over the same interval. The mix batch
holds the table at 2,048 inputs with 256 readers. Marking one reader
took 2.62 ms, a quarter took 28.08 ms, either half took about 48 ms
and all took 95.91 ms. The count of marked formulas mattered much more
than which half was marked. The short batch brackets the 16-cell
sharing cutoff. At that size fixed overhead and timing noise are large.

The contrast batch uses 128 formulas and 4,096 inputs. Legacy
one-cell arrays have the same array tag without the cell metadata
index. All times below are repeat edits in ms.

| Operation | DNA plain | DNA marked | DNA legacy | Excel plain | Excel marked | Excel legacy |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| A1 only | 0.97 | 0.94 | 0.79 | 1.88 | 1.32 | 1.30 |
| SUM | 2.01 | 104.57 | 109.83 | 1.76 | 1.75 | 1.99 |
| SUM on unchanged C | 2.10 | 114.19 | 102.68 | 1.65 | 2.65 | 2.05 |
| AVERAGE | 3.08 | 140.18 | 116.48 | 1.74 | 2.17 | 2.56 |
| MAX | 12.17 | 36.25 | 32.60 | 1.81 | 1.58 | 1.71 |
| SUMIF | 3.35 | 85.39 | 81.46 | 3.04 | 2.94 | 3.40 |
| COUNTIF | 2.44 | 53.26 | 40.69 | 2.74 | 3.70 | 3.06 |
| Exact MATCH last | 1.68 | 32.09 | 30.36 | 2.83 | 2.21 | 1.89 |
| Exact MATCH first | 1.33 | 3.39 | 2.75 | 1.12 | 1.19 | 1.25 |
| Approximate MATCH last | 2.11 | 1.90 | 2.44 | 1.29 | 1.11 | 1.45 |

The sum still slows down when its range is a constant column and
the formula adds A1 separately. Adding an actual `SEQUENCE(1)`
to the sum in the spill batch also reproduced the effect at this
size, with 2.67 ms plain, 101.02 marked and 101.15 legacy in DNA.
Direct A1 reads, first-row hits and approximate MATCH on sorted
inputs show why the array tags alone cannot explain the total time.

## Why these controls matter

The workbook has separate B formulas with one result each. No two
formulas overlap. No search references B and none reads its own
output. The behavior is consistent with the following code paths in
the measured build.

* [Calculation setup](../../crates/calc-engine/src/recalc.rs#L10510)
  marks a reader as `own` when its role differs from `ArrayRole::Cell`,
  among other conditions. This lets a formula have its own view of a
  range when sharing could change what it sees.
* [Range reuse](../../crates/calc-engine/src/read.rs#L1863) excludes
  those readers from [shared sums and shared cell values](../../crates/calc-engine/src/read.rs#L3110).
  For identical sums, that can replace one pass and N cheap reads
  with N passes over M cells.
* [Exact searches](../../crates/calc-engine/src/read.rs#L3076)
  include the caller in the [index key](../../crates/calc-engine/src/lines.rs#L125)
  for those same readers. The first request records the key. The second
  can build a [search index](../../crates/calc-func/src/catalogue/lookup/index.rs#L95)
  that stores positions by distinct value. Reading through the last
  element on the second search can therefore populate N separate
  indexes. A first-element hit can stop after the
  [first run of cells](../../crates/calc-engine/src/lines.rs#L182).
  This explains why the order matters even with the same search keys.

The observed growth fits these mechanisms within the measured range.
It does not establish an unbounded complexity law. The implementation
has [limits on retained lines and cells](../../crates/calc-engine/src/lines.rs#L35).
The tests exercise independent readers. Cases that need a private view
of their own prior results require separate correctness checks.

## Measurement and reproduction

11 batches, 257 distinct settings and 789 paired trials, including
a separate six-setting recheck. Three trials per point, with medians
and ranges in the CSV. One native Windows worker, optimized `perf`
harness from [a7b7431a8](https://github.com/DnaCalc/DnaCalc/tree/a7b7431a844227367dad3d08ea6b8e28ea4beee8)
on checkout `14122ed4d`. The existing executable's SHA-256 was
`DE8E7A4BCF8501E061E3C4EC99C4A772D03840E15BE87002B4A68BBC85E470FB`.
The intervening changes did not affect these reader paths.
Excel 16.0 build 20729 reported 16 threads. The native batches ran
first. One guarded private Excel session then opened byte-identical
copies in batch order. The commands below use a fresh session per batch.

All tested calculations returned the exact expected integers through
the edit cycle. Checks covered every B row, the DNA publication
count, saved and reopened results, and the first blank below B in
Excel. A separate check verified fixture XML, formulas, metadata,
input values, file hashes and medians.

The CSV separates open, first calculation or Excel warmup, full,
edits, DNA dispatch, save and memory. Edits include calculation and
publication. Excel times include COM and opening may calculate.
Generation and result checks are outside the calculation intervals.
Peaks are DNA process high-water marks. Lifetime peaks include
import, verification and save. No Excel memory or navigation is
measured here. Compare trends within each engine given the different
call boundaries and thread counts.

Run from the repository root in PowerShell 7 with fresh output folders.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-RoleBatch($Batch,$Readers,$Inputs,$Shapes) {
    ./tools/scale-suite/run.ps1 -Roles -Readers $Readers -Inputs $Inputs -Shapes $Shapes -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/roles-$Batch"
}
Invoke-RoleBatch contrast '128' '4096' 'sum-plain,sum-marked,sum-legacy,countif-plain,countif-marked,countif-legacy,sumif-plain,sumif-marked,sumif-legacy,max-plain,max-marked,max-legacy,average-plain,average-marked,average-legacy,fixed-plain,fixed-marked,fixed-legacy,point-plain,point-marked,point-legacy,match-plain,match-marked,match-legacy,head-plain,head-marked,head-legacy,binary-plain,binary-marked,binary-legacy'
Invoke-RoleBatch index '16,64,256' '256,1024,4096' 'twice-plain,twice-marked,reverse-plain,reverse-marked,single-plain,single-marked'
Invoke-RoleBatch order '64,256' '4096' 'twice-legacy,reverse-legacy,single-legacy'
Invoke-RoleBatch surface '16,64,256' '128,1024,4096' 'sum-plain,sum-marked,countif-plain,countif-marked,match-plain,match-marked'
Invoke-RoleBatch mix '256' '2048' 'sum-plain,sum-one,sum-quarter,sum-half,sum-tail,sum-marked,twice-plain,twice-one,twice-quarter,twice-half,twice-tail,twice-marked,countif-plain,countif-one,countif-quarter,countif-half,countif-tail,countif-marked'
Invoke-RoleBatch short '256' '15,16,17,18,64' 'sum-plain,sum-marked,twice-plain,twice-marked'
Invoke-RoleBatch spill '32,128' '512,4096' 'sequence-plain,sequence-marked,sequence-legacy'
Invoke-RoleBatch wide '64' '16384,32768' 'sum-plain,sum-marked,point-plain,point-marked,twice-plain,twice-marked,reverse-plain,reverse-marked,countif-plain,countif-marked'
Invoke-RoleBatch keys '128' '4096' 'twice-marked-k2,twice-marked-k128,twice-marked-k896,twice-marked-k897,twice-marked-k1791,twice-marked-k1792,twice-marked-k1793,twice-marked-k1794,twice-marked-k3584,twice-marked-k3585,twice-marked-k4096,reverse-marked-k2,twice-plain-k2,reverse-marked-k1792,twice-plain-k1792,reverse-marked-k1793,twice-plain-k1793,reverse-marked-k4096,twice-plain-k4096'
Invoke-RoleBatch recheck '256' '4096' 'reverse-marked,twice-marked,single-marked,twice-plain,reverse-plain,single-plain'
Invoke-RoleBatch jump '32,128' '1024,8192' 'jump-plain,jump-marked,lead-plain,lead-marked,back-plain,back-marked'
```
