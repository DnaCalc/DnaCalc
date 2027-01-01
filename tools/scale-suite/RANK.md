# Sorting before the key formulas have calculated

At 256 rows the first calculation of a SORTBY took **1,922 ms**.
Adding `+0*SUM(E1:E256)` to the same formula reduced it to **4.15 ms**.
Both sheets returned the same 256 integers. On the next full calculation
both took under 2 ms. This gap would be easy to miss in a test that
warms up the calculation chain before timing it.

[Fixture definitions](README.md#sorting-with-calculated-keys) · [161 configurations and 495 paired trials](rank-fc2bc36cb.csv)

## One spill and one formula per key

In `second`, C holds IDs 1 to N, D is all ones and E contains
`=C1+0*$A$1` filled down. The formula in B1 for N = 256 is

```excel
=SORTBY(C1:C256,D1:D256,1,INDIRECT("E1:E256")+0,1)+$A$1
```

The first key always ties, so the second decides the order. R in the
table means the INDIRECT reference. The first four timing columns
measure DNA's initial calculation after import. The final columns
are for 256 rows. Times are median milliseconds.

| Operation | 32 | 64 | 128 | 256 | Full | Edit | Peak private MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| SORT(R) | 2.22 | 3.81 | 4.78 | 7.69 | 1.23 | 1.65 | 4.81 |
| SORT(R+0) | 3.59 | 12.18 | 67.57 | 376.75 | 1.73 | 1.99 | 4.89 |
| FILTER(R+0), all kept | 2.07 | 2.59 | 4.12 | 6.26 | 1.61 | 1.85 | 4.87 |
| R+0 as sole SORTBY key | 7.73 | 37.27 | 211.78 | 1,237.45 | 1.43 | 1.71 | 10.03 |
| R+0 as second key | 13.08 | 72.53 | 361.90 | 1,921.64 | 1.59 | 3.02 | 10.67 |
| R+0 as third key | 14.95 | 109.29 | 507.36 | 2,877.64 | 1.76 | 2.43 | 16.16 |
| OFFSET+0 as second key | 11.00 | 75.55 | 359.19 | 2,024.31 | 1.52 | 1.73 | 10.66 |
| R alone as second key | 3.77 | 4.75 | 11.29 | 26.28 | 1.66 | 1.73 | 5.08 |
| E range + 0 as second key | 1.40 | 2.25 | 2.24 | 3.04 | 1.57 | 1.96 | 4.64 |
| Second key R+0, also reference E in a zero term | 1.86 | 2.37 | 3.30 | 4.15 | 1.94 | 2.57 | 4.70 |

For the second key, 8× as many rows took 147× as long on the first
calculation. That corresponds to an observed exponent of 2.4 across
these sizes. At 256 rows the three samples spanned 1,853–2,192 ms
versus 3.40–4.75 ms with the extra SUM. Import medians were 5.49 and
6.10 ms. The gap persisted at 128 rows with four requested DNA workers
(288 versus 2.79 ms). The machine was shared, so compare the scale of
the differences rather than small changes between batches.

Excel opened the same two 256-row cases in 176 and 140 ms. Its first
explicit full calculation took 2.85 and 1.82 ms, the next 2.22 and
1.70 ms and the automatic edit 4.54 and 2.89 ms. Excel can calculate
during open. Its COM open and full timings do not isolate the same
interval as DNA's initial calculation.

## What changes the result

**Calculated keys versus literals.** Keep all 256 rows and replace
formula keys with literal copies. The first calculation of `second`
took 4.68, 43.66, 132, 668, 1,415 and 1,922 ms for 8, 32, 64,
128, 192 and 256 calculated keys. Moving 128 formulas from the top
to the bottom took 645 ms. For 64 calculated keys, increasing the
array from 128 to 256 rows took the median from 85.8 to 132 ms.
The number of pending formulas and the array length both matter.

**One extra reference.** At 128 rows, `second` and the version with a
zero times SUM of C took 304 and 313 ms in the same batch. A zero times
SUM of E reduced that to 2.51 ms, ROWS of E to 2.34 ms, and an
unselected IF branch containing SUM of E to 2.95 ms. The position of
a single reference mattered too.

Keep all 128 key formulas and append only `+0*E1`. Now move that
reference down column E without changing the sort expression. This is
`pre-at`. Every position still publishes all 129 results.

| Extra reference | E1 | E2 | E16 | E32 | E64 | E96 | E120 | E127 | E128 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Initial ms | 355 | 318 | 248 | 161 | 85.0 | 28.2 | 5.44 | 2.93 | 2.80 |

The timing follows which precedent is explicit even though its value
has no effect on the result. This points to when the sort runs relative
to its key formulas.

**Ties and input order.** For 128 descending IDs with calculated keys,
`indirect-array-calc` took 3.26 ms without ties and 375 ms for
64 tied pairs. A single tied pair took 3.95 ms. With all pairs tied,
removing +0 took 10.2 ms and using literal keys took 1.88 ms.
The calculated keys and their sort direction reverse together on edit.

There is also a strong order effect. Alternate the lowest and highest
remaining IDs instead. With groups of 2, 3 and 4 IDs the initial
times were 283, 9.05 and 347 ms. In descending input order those
same group sizes took 375, 363 and 326 ms. The group of three
is worth tracing to see which key first makes the sort wait.

**Changing the source on an edit.** Switching from E to F and back
through INDIRECT or OFFSET did not reproduce the initial delay. At
128 rows with both key columns calculated, the first calculations took
326 and 339 ms. All three edits took under 2.5 ms each by median.
The inactive column negates the keys, so choosing the wrong column
would have reversed the result.

**UNIQUE.** With all numeric IDs distinct, UNIQUE(R+0) took 54 ms at
96 calculated keys and 724 ms at 192. At 192 rows, leaving half the
keys literal brought the time to 61 ms. With all keys calculated,
UNIQUE(R), UNIQUE of the direct range plus zero and the separate
zero times SUM control took 6.86, 4.66 and 5.70 ms. A full calculation
after the initial 724 ms took 1.62 ms. This is separate from the
[mixed-key comparison cases](UNIQUE.md).

## Where to investigate

The [comparison plan](../../crates/calc-fml/src/eval/run.rs#L4849)
allows SORT and SORTBY to encounter unread elements during comparison.
[The sort comparison](../../crates/calc-func/src/catalogue/arrays.rs#L685)
asks for an unread element when a tie reaches that key.
[The evaluator](../../crates/calc-fml/src/eval/run.rs#L2607) can then
supply that element and retry. [Supplying a value](../../crates/calc-fml/src/eval/run.rs#L3303)
can scan and copy an array. UNIQUE has its own
[pairwise check for unread elements](../../crates/calc-fml/src/eval/run.rs#L4918).

These are leads for profiling. Count retries, comparisons and copied
elements as K changes. The timings alone cannot establish which part
dominates or the exact asymptotic cost.

## Reproduce

Run from the repository root with PowerShell 7. The commands follow
the CSV batch order and use a new folder each time.

```powershell
cargo build --locked --profile perf -p xtask-harness
$options=@{Rank=$true; Runs=3; PrivateMiB=768; Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'sort-plus,material,filter-plus,sort-key,second,second-ref,second-offset,second-direct,second-static,third-key' -Length 32 -Group 32
& ./tools/scale-suite/run.ps1 @options -Shapes 'sort-plus,material,filter-plus,sort-key,second,second-ref,second-offset,second-direct,second-static,third-key' -Length 64 -Group 64
& ./tools/scale-suite/run.ps1 @options -Shapes 'read,plus,direct-plus,sort-plus,material,filter,filter-plus,sum-plus,sort-key,second,second-ref,second-offset,second-direct,second-static,third-key,swap,fixed,swap-offset,fixed-offset' -Length 128 -Group 128
& ./tools/scale-suite/run.ps1 @options -Shapes 'sort-plus,material,filter-plus,sort-key,second,second-ref,second-offset,second-direct,second-static,third-key' -Length 256 -Group 256
& ./tools/scale-suite/run.ps1 @options -Shapes 'second,second-last,second-direct,sort-key,sort-plus' -Length '128,256' -Group '8,32,64'
& ./tools/scale-suite/run.ps1 @options -Shapes 'pre-first,pre-last,pre-rows,pre-dead,pre-other,second,second-static' -Length 128 -Group 128
& ./tools/scale-suite/run.ps1 @options -Shapes 'distinct,distinct-plus,distinct-direct,distinct-static' -Length 96 -Group '16,48,96'
& ./tools/scale-suite/run.ps1 @options -Shapes 'second,second-ref,second-static,third-key,sort-plus,filter-plus' -Length 128 -Group 128 -Threads 4
& ./tools/scale-suite/run.ps1 @options -Shapes 'second,second-last,second-direct,sort-key,sort-plus' -Length 256 -Group '128,192'
& ./tools/scale-suite/run.ps1 @options -Shapes 'indirect-array-asc-calc,indirect-array-zip-calc,indirect-array-one-calc' -Length 128 -Group '2,16,64'
& ./tools/scale-suite/run.ps1 @options -Shapes 'pre-at' -Length 128 -Group '1,2,16,32,64,96,120,127,128'
& ./tools/scale-suite/run.ps1 @options -Shapes 'indirect-array-calc,indirect-array-zip-calc,indirect-array-one-calc,indirect-calc,indirect-array' -Length 128 -Group '1,2,3,4,128'
& ./tools/scale-suite/run.ps1 @options -Shapes 'distinct,distinct-plus,distinct-direct,distinct-static' -Length 192 -Group '96,192'
```

Captured on Windows x64 at checkout `fc2bc36cbb6593b95d8df36ccfca9421006849b7`.
Reused the native perf build from `a9c41e37cfdf41ab8c6c2525c00275a31d656a78`
with the edit cycle published in `bcb661bf9`. The tested calculation
and evaluation sources matched the checkout. Harness SHA-256
`E9CB981537550E335AD8AE2E4A4FF136C822D1C1F8F16A6BBD1D9531CF6FD9CB`.
One requested DNA worker except the four-worker repeat. Guarded private
Excel 16.0 build 20729 reported 16 calculation threads.

Each batch used three trials per point and hash-checked identical
inputs across engines. Four configurations recur as controls. The CSV records microseconds and bytes. DNA
ran in fresh processes. Generation, opening, external validation and
saving are outside calculation timers. Edits include dispatch.
Process peak private bytes cover the saved-file checks too. Excel memory
was not sampled. Excel timings include COM for opening, CalculateFull
and writing A1 under automatic calculation. These tests omit navigation.

All reported trials passed the output and edit checks. DNA also checked
publication counts, saved values and reopened calculation. An interrupted
private Excel session and preliminary input-order experiments are excluded.
