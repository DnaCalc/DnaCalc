# Editing a model shared by many What-If Analysis data tables

[Generator](trials.ps1) · [Parameters](README.md#what-if-analysis-data-tables) · [All timings and ranges](trials-9433c0ba3.csv)

In a workbook with 512 one-result data tables, **editing one ordinary
input took 478.14 ms in DNA, about 76 times a full calculation** of
the same workbook. The median time just to dispatch the edit was
471.88 ms. All three repeat edits took 477–489 ms. Consolidating
the same 512 results into a single table brought the edit to 3.29 ms.

The sharper gap with Excel came when each table used a different
substitution cell. DNA took **494.67 ms** on repeat versus **87.64 ms**
in Excel. Both engines returned every expected result.

## Split one table into many

N counts trial results. M counts tables. Each trial temporarily
substitutes a value from column D into an input in C. The formula
above the result column adds A1. Editing A1 changes all results.
Column B reads them in order. Row i must give i + A1.

`stack` reuses C1 as the substitution cell for all tables. `separate`
uses a different input cell for each table. `plain` keeps the layout,
including the headers, and adds the trial values with ordinary formulas.

All times are medians of three runs in milliseconds. Repeat means the
second edit from 1 to 2 after a restore to 1. Dispatch ends when DNA
accepts the change, before the runner asks for recalculation. The
[runner](../xtask-harness/src/bench_growth.rs#L1084) includes dispatch
in edit times. Published counts refer to DNA.

| Case | N | M | Published on edit | DNA full | Excel full | DNA repeat | Dispatch within repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `stack` | 512 | 1 | 1025 | 3.43 | 7.04 | 3.29 | 0.24 | 6.60 |
| `stack` | 512 | 4 | 1028 | 3.57 | 8.65 | 4.43 | 1.31 | 8.05 |
| `stack` | 512 | 32 | 1056 | 4.00 | 16.38 | 12.84 | 9.04 | 16.19 |
| `stack` | 512 | 128 | 1152 | 3.95 | 49.73 | 57.30 | 52.26 | 57.86 |
| `separate` | 512 | 128 | 1152 | 4.70 | 28.36 | 59.25 | 54.52 | 27.53 |
| `stack` | 512 | 256 | 1280 | 5.34 | 126.40 | 174.81 | 169.56 | 119.04 |
| `separate` | 512 | 256 | 1280 | 5.66 | 47.13 | 168.23 | 160.70 | 45.37 |
| `stack` | 512 | 512 | 1536 | 6.32 | 316.90 | 478.14 | 471.88 | 304.99 |
| `separate` | 512 | 512 | 1536 | 8.20 | 87.14 | 494.67 | 486.17 | 87.64 |
| `plain` | 512 | 512 | 1536 | 3.02 | 1.12 | 4.00 | 0.45 | 1.67 |

With 512 results the shared-input case was faster than Excel with
32 tables, close at 128 and slower at 256 and 512. Excel also slowed
down with more tables. Giving each its own substitution cell helped
Excel substantially at 512. DNA dispatch still took 486.17 ms.

### Increasing the number of results and tables together

| Case | N | M | Published on edit | DNA full | Excel full | DNA repeat | Dispatch within repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `stack` | 8 | 8 | 24 | 0.19 | 2.43 | 0.19 | 0.08 | 2.44 |
| `stack` | 16 | 16 | 48 | 0.32 | 4.76 | 0.54 | 0.24 | 4.17 |
| `stack` | 32 | 32 | 96 | 0.47 | 6.43 | 1.16 | 0.72 | 6.25 |
| `stack` | 64 | 64 | 192 | 0.76 | 14.94 | 3.62 | 2.87 | 15.61 |
| `stack` | 128 | 128 | 384 | 1.59 | 52.02 | 14.99 | 13.46 | 52.93 |
| `stack` | 256 | 256 | 768 | 3.05 | 104.94 | 79.05 | 75.99 | 106.34 |
| `stack` | 512 | 512 | 1536 | 6.32 | 316.90 | 478.14 | 471.88 | 304.99 |

From 64 to 512 one-result tables, 8× the size gave about 132× the
DNA repeat time and 8.4× the full calculation time. This is observed
growth over a finite interval. It does not establish an asymptotic
exponent.

### The first few tables and the length of a single table

| Case | N | M | Published on edit | DNA full | Excel full | DNA repeat | Dispatch within repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `stack` | 768 | 1 | 1537 | 5.18 | 10.46 | 4.67 | 0.22 | 8.92 |
| `stack` | 768 | 2 | 1538 | 5.77 | 10.29 | 5.97 | 1.19 | 10.85 |
| `stack` | 768 | 3 | 1539 | 5.46 | 10.98 | 6.42 | 1.71 | 10.45 |
| `stack` | 768 | 4 | 1540 | 5.26 | 10.67 | 6.77 | 1.98 | 10.29 |
| `stack` | 768 | 8 | 1544 | 5.39 | 11.61 | 8.46 | 3.53 | 12.40 |
| `stack` | 768 | 16 | 1552 | 5.19 | 14.51 | 12.29 | 6.86 | 14.70 |
| `stack` | 1023 | 1 | 2047 | 6.94 | 13.28 | 6.10 | 0.28 | 12.68 |
| `stack` | 1024 | 1 | 2049 | 6.46 | 13.56 | 7.08 | 0.32 | 12.58 |
| `stack` | 1025 | 1 | 2051 | 6.71 | 13.01 | 5.84 | 0.25 | 11.14 |
| `stack` | 2048 | 1 | 4097 | 13.24 | 21.98 | 11.12 | 0.35 | 22.05 |

The CSV also holds ordinary formula controls, a complete doubling
series at 128 results and a four-worker replay. At 512 results across
32 tables, requesting four DNA workers gave 11.49 ms versus 12.84 ms
for one. Dispatch still took 8.25 ms. There was no comparable jump
across 1,024 results in one table, where the
[table self-reference check](../../crates/calc-engine/src/table_waits.rs#L271)
changes behavior.

## How many tables the edit reaches

Keep the tables and all B readers. Move the addition of A1 from
the table header into B for each table that should remain unchanged.
Every B value still changes on every edit. `quiet` changes no table
results. `touch` changes the first table alone. `link` changes all
tables through a single intermediate formula in G1.

| Case | N | M | Published on edit | DNA full | Excel full | DNA repeat | Dispatch within repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `quiet` | 512 | 512 | 512 | 6.48 | 326.86 | 2.37 | 0.80 | 361.37 |
| `touch` | 512 | 512 | 514 | 9.11 | 304.44 | 3.50 | 0.94 | 336.57 |
| `link` | 512 | 512 | 1537 | 7.29 | 325.85 | 598.45 | 588.70 | 306.42 |
| `stack` | 512 | 512 | 1536 | 6.32 | 316.90 | 478.14 | 471.88 | 304.99 |

At 512 tables, even with one intervening formula the dispatch took
588.70 ms. With only one table reached, the entire edit took 3.50 ms.
With all additions moved to B, DNA published just the 512 B changes
in 2.37 ms. Excel still took 361.37 ms. We checked its values but did
not count which cells it evaluated. This suggests a follow-up on
when Excel refreshes data tables after unrelated changes.

### Same number of changes, different positions

The front and back cases reach the first or last K tables. With 256
one-result tables, reaching the last 128 took **29.65 ms** compared
with **20.40 ms** for the first 128. The three-run ranges were
26.92–33.83 and 18.58–21.73 ms. Both published 512 results. With 128
four-result tables, the last 32 were again costlier than the first 32.
At K = 128 the two arrangements converge because both reach all tables.

| Case | N | M | Published on edit | DNA full | Excel full | DNA repeat | Dispatch within repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `quiet` | 256 | 256 | 256 | 3.17 | 118.03 | 1.16 | 0.35 | 118.20 |
| `touch` | 256 | 256 | 258 | 3.16 | 127.20 | 1.58 | 0.39 | 119.24 |
| `front2` | 256 | 256 | 260 | 3.15 | 122.53 | 1.43 | 0.44 | 130.80 |
| `front4` | 256 | 256 | 264 | 3.07 | 111.69 | 1.86 | 0.52 | 130.96 |
| `front8` | 256 | 256 | 272 | 3.21 | 109.68 | 1.95 | 0.79 | 139.20 |
| `front16` | 256 | 256 | 288 | 3.17 | 128.20 | 2.47 | 1.29 | 114.03 |
| `front32` | 256 | 256 | 320 | 3.13 | 122.27 | 3.67 | 2.39 | 131.22 |
| `front64` | 256 | 256 | 384 | 3.18 | 106.90 | 7.38 | 5.73 | 128.44 |
| `front128` | 256 | 256 | 512 | 2.97 | 124.95 | 20.40 | 18.35 | 112.04 |
| `stack` | 256 | 256 | 768 | 2.97 | 121.99 | 83.97 | 80.25 | 121.88 |
| `back1` | 256 | 256 | 258 | 3.46 | 113.92 | 1.47 | 0.40 | 117.84 |
| `back8` | 256 | 256 | 272 | 3.09 | 105.57 | 2.03 | 0.89 | 110.94 |
| `back32` | 256 | 256 | 320 | 3.30 | 114.21 | 4.87 | 3.38 | 108.42 |
| `back128` | 256 | 256 | 512 | 3.25 | 119.84 | 29.65 | 27.58 | 118.89 |
| `front2` | 512 | 128 | 522 | 4.35 | 63.92 | 2.37 | 0.64 | 56.16 |
| `back2` | 512 | 128 | 522 | 4.83 | 55.62 | 2.28 | 0.64 | 52.65 |
| `front32` | 512 | 128 | 672 | 4.37 | 55.02 | 7.38 | 4.85 | 59.95 |
| `back32` | 512 | 128 | 672 | 4.26 | 55.91 | 9.81 | 7.24 | 57.19 |
| `front128` | 512 | 128 | 1152 | 4.44 | 52.05 | 56.05 | 52.10 | 59.39 |
| `back128` | 512 | 128 | 1152 | 4.32 | 61.80 | 57.47 | 52.05 | 61.76 |

### Where to look in DNA

During [edit processing](../../crates/calc-engine/src/edit.rs#L956)
the engine identifies tables reached through other tables.
[behind_another](../../crates/calc-engine/src/table_waits.rs#L214)
returns early for one table. With several, it collects the tables
concerned. For each, it can scan the reached nodes again to form a
set of other table cells and repeat a dependency traversal.
[Testing table membership](../../crates/calc-engine/src/data_table.rs#L1380)
can call a [linear search through table definitions](../../crates/calc-doc-model/src/definitions.rs#L1410).
That combination could explain the sensitivity to both count and
position. The phase measurements identify dispatch. They do not
time the individual loops.

## One table with several outputs per substitution

Now M is the width of one grid. Column trials substitute a new value
per row and evaluate M header formulas. Row trials substitute a value
per column. Two-input trials evaluate one corner formula with both
substitutions. The ordinary formula controls keep the same geometry.
All results are checked through B, including which input goes to
which axis in the two-input case.

| Case | N | M | Published on edit | DNA full | Excel full | DNA repeat | Dispatch within repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `column` | 256 | 16 | 528 | 1.76 | 1.39 | 1.72 | 0.13 | 1.50 |
| `row` | 256 | 16 | 528 | 1.67 | 1.83 | 1.57 | 0.13 | 2.15 |
| `both` | 256 | 16 | 513 | 1.89 | 3.92 | 1.90 | 0.12 | 4.09 |
| `copy-column` | 256 | 16 | 528 | 1.03 | 1.04 | 1.04 | 0.13 | 1.24 |
| `copy-row` | 256 | 16 | 528 | 1.12 | 1.08 | 1.36 | 0.20 | 1.03 |
| `copy-both` | 256 | 16 | 513 | 1.21 | 1.12 | 1.00 | 0.15 | 1.26 |
| `column` | 256 | 256 | 768 | 2.65 | 1.64 | 3.28 | 0.22 | 1.78 |
| `row` | 256 | 256 | 513 | 2.69 | 4.06 | 1.65 | 0.12 | 3.87 |
| `both` | 256 | 256 | 513 | 2.02 | 4.25 | 1.88 | 0.11 | 4.49 |

### A model shared by the headers

Here 128 helper formulas in UB read the trial input. A single formula
in UA1 reads the first helper (`one128`) or their mean (`sum128`).
All output formulas use UA1. In the column layout, changing from
one column to 128 columns reduces the number of distinct input
substitutions from 128 to one. The 128 results stay distinct.

| Case | N | M | Published on edit | DNA full | Excel full | DNA repeat | Dispatch within repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `column-sum128` | 128 | 1 | 257 | 11.19 | 4.73 | 11.32 | 0.12 | 3.77 |
| `column-sum128` | 128 | 16 | 272 | 10.81 | 1.81 | 12.15 | 0.12 | 1.61 |
| `column-sum128` | 128 | 128 | 384 | 11.33 | 1.70 | 11.57 | 0.14 | 1.65 |
| `column-one128` | 128 | 1 | 257 | 1.34 | 4.84 | 0.87 | 0.05 | 3.73 |
| `column-one128` | 128 | 16 | 272 | 1.45 | 1.51 | 1.14 | 0.08 | 1.66 |
| `column-one128` | 128 | 128 | 384 | 1.74 | 1.95 | 1.27 | 0.11 | 1.75 |
| `row-sum128` | 128 | 1 | 384 | 12.97 | 1.60 | 11.35 | 0.16 | 1.74 |
| `row-sum128` | 128 | 16 | 264 | 10.96 | 1.82 | 10.51 | 0.11 | 2.67 |
| `row-sum128` | 128 | 128 | 257 | 12.50 | 4.69 | 11.22 | 0.11 | 5.07 |
| `row-one128` | 128 | 1 | 384 | 1.76 | 1.74 | 1.23 | 0.10 | 1.97 |
| `row-one128` | 128 | 16 | 264 | 1.29 | 1.74 | 1.04 | 0.08 | 1.98 |
| `row-one128` | 128 | 128 | 257 | 1.29 | 4.42 | 1.07 | 0.08 | 4.10 |
| `both-sum128` | 128 | 1 | 257 | 11.12 | 5.15 | 12.46 | 0.13 | 4.72 |
| `both-sum128` | 128 | 16 | 257 | 12.16 | 5.68 | 12.24 | 0.11 | 5.07 |
| `both-sum128` | 128 | 128 | 257 | 10.87 | 4.84 | 10.88 | 0.10 | 5.06 |
| `copy-both-sum128` | 128 | 1 | 257 | 0.91 | 0.87 | 0.51 | 0.09 | 1.43 |
| `copy-both-sum128` | 128 | 16 | 257 | 1.03 | 1.14 | 0.57 | 0.07 | 2.54 |
| `copy-both-sum128` | 128 | 128 | 257 | 1.15 | 1.02 | 0.50 | 0.08 | 1.42 |

For the column sum model, one substitution with 128 outputs took
11.57 ms on repeat in DNA, close to 11.32 ms for 128 substitutions
with one output each. Reading one helper took 1.27 ms at width 128.
Excel fell from 3.77 to 1.65 ms as the column grid widened. In the
row layout the same change increased its repeat from 1.74 to 5.07 ms.
DNA [shares sets of affected formulas](../../crates/calc-engine/src/data_table.rs#L302)
but creates a [new memo for each table cell](../../crates/calc-engine/src/data_table.rs#L359).
This is a candidate for repeated model evaluation, separate from the
dispatch cost of many tables.

## Other formulas that read a trial input

Here M counts additional formulas beside one vertical table. They
read an unrelated cell (`idle`), the trial input independently
(`fan`) or form a chain starting there (`chain`). These three do not
feed the result. Head and tail use just one of the independent
formulas. Total uses their mean and walk uses the end of the chain.

| Case | N | M | Published on edit | DNA full | Excel full | DNA repeat | Dispatch within repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `idle` | 32 | 512 | 65 | 1.39 | 1.60 | 0.39 | 0.08 | 1.56 |
| `fan` | 32 | 512 | 65 | 1.73 | 4.01 | 0.63 | 0.13 | 3.73 |
| `head` | 32 | 512 | 65 | 1.53 | 3.73 | 0.52 | 0.08 | 3.38 |
| `tail` | 32 | 512 | 65 | 1.30 | 3.61 | 0.54 | 0.07 | 3.38 |
| `total` | 32 | 512 | 65 | 12.68 | 5.36 | 10.66 | 0.11 | 3.78 |
| `chain` | 32 | 512 | 65 | 1.58 | 3.52 | 0.42 | 0.04 | 3.30 |
| `walk` | 32 | 512 | 65 | 24.94 | 4.02 | 24.57 | 0.11 | 4.32 |
| `idle` | 64 | 2048 | 129 | 4.45 | 2.25 | 0.66 | 0.10 | 2.15 |
| `fan` | 64 | 2048 | 129 | 5.25 | 18.49 | 1.27 | 0.12 | 16.61 |
| `chain` | 64 | 2048 | 129 | 4.35 | 16.68 | 1.05 | 0.10 | 16.79 |
| `total` | 64 | 256 | 129 | 14.02 | 4.41 | 11.53 | 0.13 | 3.93 |
| `walk` | 64 | 256 | 129 | 23.61 | 4.63 | 25.80 | 0.12 | 3.93 |
| `chain` | 64 | 256 | 129 | 1.10 | 4.19 | 0.75 | 0.12 | 4.06 |

With 32 trials and 512 links, feeding the chain's last value to the
model raised the DNA repeat from 0.42 to 24.57 ms. Excel went from
3.30 to 4.32 ms. Using the mean of 512 independent formulas took
10.66 ms in DNA. With 64 trials and 256 links the DNA repeat took
25.80 ms with only 0.12 ms spent dispatching the edit. This cost is
in calculation, unlike the slowdown when splitting the tables.

## Measurement and reproduction

Windows, revision `9433c0ba3966aa971663586f50a6db04da8a8f2a`, native
perf build with SHA-256
`5CC597768E023E89EB4FB44982B9431F065D60C656FBE74643C2986867BB9B18`.
The 20 batches cover 294 points, 274 distinct settings and 46 shapes.
There were 263 distinct workbook hashes. Some controls are identical,
such as using the same or separate inputs with just one table. All 882 pairs passed. DNA requested one worker in fresh processes.
The four-worker replay added 54 DNA trials using identical files.
Excel 16.0 build 20729 reported 16 threads in one guarded private
session. Reproduction below uses separate sessions per batch.

The suite generates macro-free workbooks and checks SHA-256 before
Excel opens the files. Every XML data table result starts at zero,
which cannot satisfy the checks. Both engines must produce the exact
small integers in B after first and full calculation and each edit
1 → 2 → 1 → 2. DNA checks publication counts, cached results after
save and results after reopening and recalculating. Excel also checks
the cell below the output stays empty. Checks are outside the timers.

The CSV gives times in microseconds and memory in bytes. The
`formulas` and `edited_formulas` columns give the expected DNA
publication counts on full calculation and an edit respectively. It separates
open, first or warmup, full, edit, restore, repeat and DNA save.
Excel times include COM and open can include calculation. DNA peaks
cover the whole process including checks and save. Maximum private
peak was 20.29 MiB. No Excel memory or navigation times were measured.
Use fresh output folders and run from the repository root.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-TrialsBatch($Id,$N,$M,$Shapes){
    ./tools/scale-suite/run.ps1 -Trials -Shapes $Shapes -Readers $N -Inputs $M `
        -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/trials-$Id"
}
Invoke-TrialsBatch count '128' '1,2,4,8,16,32,64,128' 'stack,separate,plain,plain-separate'
Invoke-TrialsBatch readers '32,128,512' '1,32' 'stack,separate,plain'
Invoke-TrialsBatch split '512' '4,128,256,512' 'stack,separate,plain'
Invoke-TrialsBatch square8 '8' '8' 'stack,separate,plain'
Invoke-TrialsBatch square16 '16' '16' 'stack,separate,plain'
Invoke-TrialsBatch square32 '32' '32' 'stack,separate,plain'
Invoke-TrialsBatch square64 '64' '64' 'stack,separate,plain'
Invoke-TrialsBatch square256 '256' '256' 'stack,separate,plain'
Invoke-TrialsBatch grids '256' '1,4,16,64,256' 'column,row,both,copy-column,copy-row,copy-both'
Invoke-TrialsBatch helper '32' '1,16,128,512' 'idle,fan,head,tail,total,chain,walk'
Invoke-TrialsBatch reach '64' '256,1024,2048' 'idle,fan,head,tail,chain'
Invoke-TrialsBatch downstream '128' '1,2,16,128' 'quiet,touch,link,stack,plain'
Invoke-TrialsBatch many '512' '1,32,128,512' 'quiet,touch,link'
Invoke-TrialsBatch second '768' '1,2,3,4,8,16' 'stack,plain'
Invoke-TrialsBatch threshold '1023,1024,1025,2048' '1' 'stack,plain'
Invoke-TrialsBatch aspect '128' '1,8,32,128' 'column-sum32,column-one32,row-sum32,row-one32,both-sum32,copy-column-sum32'
Invoke-TrialsBatch model '128' '1,16,128' 'column-sum1,column-sum8,column-sum128,column-one128,row-sum128,row-one128,both-sum128,copy-both-sum128'
Invoke-TrialsBatch deep '4,16,64' '32,256' 'total,walk,chain,fan'
Invoke-TrialsBatch parts '256' '256' 'quiet,touch,front2,front4,front8,front16,front32,front64,front128,stack,back1,back8,back32,back128'
Invoke-TrialsBatch location '512' '128' 'front2,back2,front32,back32,front128,back128'
./tools/scale-suite/run.ps1 -Trials -Shapes 'stack,separate,plain' -Readers '32,128,512' -Inputs '1,32' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/trials-four
```
