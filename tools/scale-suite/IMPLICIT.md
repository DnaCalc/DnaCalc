# Moving a table boundary one row changes which formulas DNA publishes

[Generator](implicit.ps1) · [Parameters](README.md#implicit-intersection-and-recalculation) · [All timings and counts](implicit-39a2e473e.csv)

An edit changes a cell that **none of the 512 readers selects**.
When the referenced range exactly matches the data rows of an Excel
table, DNA publishes 514 results in 2.20 ms. Extend the table by
one blank row, leaving all cells and formulas untouched, and DNA
publishes **16,898 results in 30.06 ms**. Excel takes 1.24 and 1.40 ms
respectively. Without a table, DNA also publishes all 16,898 results.

## How to reproduce the edit

In this example N = 512, M = 64 and chain depth K = 32.

* C2:C577 contains row numbers. Only C514, the first row below the
  readers, is a formula, `=ROW()+$A$1`.
* D2:D513 reads `=@$C$2:$C$577+0`. The @ selects C2 for D2, C3 for
  D3 and so on through C513. It never selects C514.
* Each row continues through 31 more formulas, each adding 1 to the
  previous result. B reads the final value, subtracts 31 and adds A1.
  B1 also checks A1. This makes the entire path observable.
* A1 changes from 1 to 2, back to 1 and again to 2. Only the 513 B
  cells and C514 should change value. The 16,384 cells from D through
  AI return the same values throughout.

N counts reader rows and M counts unused rows below them. Repeat is
the last change. Timings are medians of three runs in **milliseconds**.
The DNA published column counts results on each edit, including
unchanged results. A publication need not mean the formula ran again.
Excel timings include COM. We have no corresponding Excel cell counts.
DNA used one requested worker unless indicated.

| Case | N | M | DNA published | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `point-outside-right-chain32` | 512 | 64 | 514 | 26.98 | 2.54 | 2.24 | 1.50 |
| `at-outside-right-chain32` | 512 | 64 | 16898 | 29.32 | 2.01 | 28.08 | 1.66 |
| `at-outside-right-table-chain32` | 512 | 64 | 514 | 27.69 | 2.08 | 2.20 | 1.24 |
| `at-outside-right-extra-chain32` | 512 | 64 | 16898 | 27.72 | 2.03 | 30.06 | 1.40 |
| `legacy-outside-right-chain32` | 512 | 64 | 16898 | 29.33 | 1.92 | 28.53 | 1.78 |

All three repeat edits for the extended table took 27.86–31.46 ms,
versus 2.16–2.39 ms for an exact match. Median dispatch accounted
for 2.27 and 0.64 ms. With four workers the same two cases took
32.34 and 2.13 ms.

## Where the reference ends

Change just the table's bottom row (`minus`, `extra`) or just the
reference's bottom row (`under`, `over`). All four keep the edited
source inside the reference here. Only the exact match uses the
smaller publication set. Trimming off all M unused rows or referencing
individual cells also avoids the excess work.

| Case | N | M | DNA published | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `at-outside-right-chain32` | 128 | 2 | 4226 | 6.95 | 1.44 | 7.19 | 1.27 |
| `at-outside-right-table-chain32` | 128 | 2 | 130 | 7.57 | 1.48 | 0.76 | 1.31 |
| `at-outside-right-minus-chain32` | 128 | 2 | 4226 | 7.24 | 1.22 | 7.01 | 1.28 |
| `at-outside-right-extra-chain32` | 128 | 2 | 4226 | 7.05 | 1.29 | 6.76 | 0.99 |
| `at-outside-right-over-chain32` | 128 | 2 | 4226 | 6.98 | 1.75 | 7.28 | 1.72 |
| `at-outside-right-under-chain32` | 128 | 2 | 4226 | 7.95 | 1.08 | 7.50 | 1.13 |
| `at-outside-right-trim-chain32` | 128 | 2 | 130 | 7.20 | 1.43 | 0.65 | 1.51 |
| `point-outside-right-chain32` | 128 | 2 | 130 | 7.27 | 1.30 | 0.93 | 1.38 |
| `point-outside-right-table-chain32` | 128 | 2 | 130 | 7.17 | 1.75 | 0.82 | 1.20 |

The `short` batch checks M = 1, 2 and 3. With M = 1, `under` excludes
the edited row and publishes 66 results. At M = 2 it includes the
edited row and publishes 578. The `width` batch moves the bottom out
as far as 4,096 extra rows. The `place` batch moves the source to
column A or a second sheet.

## Varying dependency depth and reader count

At fixed N = 128, increasing K from 1 to 128 raises DNA repeat from
0.42 to 26.91 ms without a table. With the exact table, it goes
from 0.31 to 0.74 ms. At fixed K = 32, increasing N from 8 to 512
raises the ordinary range from 0.50 to 28.08 ms. In the measured
cases the extra publication count is exactly N × K. Doubling both dimensions
quadruples the extra count, even though the number of changed values
grows only with N.

| Case | N | M | DNA published | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `at-outside-right-chain4` | 16 | 2 | 82 | 0.28 | 5.92 | 0.23 | 1.93 |
| `at-outside-right-chain64` | 16 | 2 | 1042 | 2.12 | 4.42 | 1.92 | 1.09 |
| `at-outside-right-table-chain64` | 16 | 2 | 18 | 2.21 | 5.44 | 0.22 | 5.38 |
| `at-outside-right-chain16` | 64 | 2 | 1090 | 2.25 | 1.10 | 2.30 | 1.17 |
| `at-outside-right-table-chain16` | 64 | 2 | 66 | 2.29 | 5.93 | 0.41 | 1.28 |
| `at-outside-right-chain4` | 256 | 2 | 1282 | 3.34 | 3.40 | 2.86 | 3.94 |
| `at-outside-right-chain64` | 256 | 2 | 16642 | 28.63 | 2.43 | 29.19 | 3.00 |
| `at-outside-right-table-chain64` | 256 | 2 | 258 | 30.50 | 2.12 | 1.89 | 1.26 |

## Formula spelling and actual changes

With the same table, an ordinary legacy range in arithmetic, a named
range, INDEX and a bare structured column all publish the longer
chains. Explicit @, its one-cell dynamic array form, #This Row and
direct cell references publish the smaller set.

| Case | N | M | DNA published | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `legacy-outside-right-table-chain16` | 128 | 64 | 2178 | 4.17 | 1.86 | 4.07 | 1.81 |
| `at-outside-right-table-chain16` | 128 | 64 | 130 | 3.91 | 1.79 | 0.69 | 1.52 |
| `marked-outside-right-table-chain16` | 128 | 64 | 130 | 4.52 | 1.33 | 0.89 | 1.96 |
| `index-outside-right-table-chain16` | 128 | 64 | 2178 | 4.21 | 1.38 | 4.04 | 1.92 |
| `field-outside-right-table-chain16` | 128 | 64 | 2178 | 4.30 | 2.76 | 4.04 | 1.64 |
| `this-outside-right-table-chain16` | 128 | 64 | 130 | 4.30 | 1.67 | 0.90 | 1.38 |
| `name-outside-right-table-chain16` | 128 | 64 | 2178 | 4.54 | 1.43 | 4.41 | 1.07 |
| `point-outside-right-table-chain16` | 128 | 64 | 130 | 3.53 | 1.38 | 0.74 | 1.53 |

Move the changed source one row up into the final selected position
(`inside`). That row now has to change along its whole chain. The
table with explicit @, #This Row and direct references publish the
expected extra 32 results. With the ordinary range even trimming all
unused rows leaves every chain in the publication set.

| Case | N | M | DNA published | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `at-inside-right-chain32` | 256 | 32 | 8450 | 14.87 | 2.59 | 14.62 | 6.00 |
| `at-inside-right-table-chain32` | 256 | 32 | 290 | 14.98 | 1.37 | 1.55 | 1.31 |
| `at-inside-right-trim-chain32` | 256 | 32 | 8450 | 15.07 | 1.64 | 15.17 | 2.03 |
| `point-inside-right-chain32` | 256 | 32 | 290 | 14.00 | 2.12 | 1.61 | 2.10 |
| `this-inside-right-table-chain32` | 256 | 32 | 290 | 15.00 | 1.25 | 1.55 | 1.35 |

In `ends`, only the last source row changes. With 256 readers, a
16-cell chain and U different endpoints cycled evenly, just 256/U
references include that row. The observed count is 258 + 16 × 256/U.
Repeat falls from 8.04 ms at U = 1 to 1.45 ms at U = 256. Keep the
256 different endpoints and change the first unused row instead,
and all references include it again (7.69 ms).

## Publication versus evaluation

The `work` batch gives each D formula a sum of SEQUENCE and subtracts
the known total. The published count stays at 258 while increasing
the sequence length from zero to 2,048. Full calculation rises from
0.82 to 81.68 ms, yet repeat is just 1.36 ms at the longest length.
When every source actually changes, repeat reaches 81.05 ms. This
is consistent with reuse of unchanged results despite republishing
them. The cost of propagating through many dependents is the clearer
signal here.

| Case | N | M | DNA published | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `at-outside-right-via0` | 128 | 128 | 258 | 0.82 | 2.16 | 0.65 | 1.55 |
| `at-outside-right-via2048` | 128 | 128 | 258 | 81.68 | 2.77 | 1.36 | 1.45 |
| `at-outside-right-table-via2048` | 128 | 128 | 130 | 80.05 | 2.28 | 0.54 | 1.71 |
| `at-live-right-via2048` | 128 | 128 | 513 | 75.17 | 2.91 | 81.05 | 2.83 |

## A second jump with four workers

The engine defaults to [1,024 formulas in a wave and 64 at a level](../../crates/calc-engine/src/state.rs#L611).
The scheduler checks both [the size of the order](../../crates/calc-engine/src/recalc.rs#L3291)
and [the width of the level](../../crates/calc-engine/src/recalc.rs#L3514).
The `step` and `step4` batches vary each side of these thresholds
on identical files. Times below are for the repeat edit.

| K | N | DNA published | One worker | Four workers | Excel |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 62 | 2048 | 5.42 | 5.26 | 1.35 |
| 32 | 63 | 2081 | 4.67 | 4.76 | 1.20 |
| 32 | 64 | 2114 | 5.52 | 18.91 | 1.03 |
| 32 | 65 | 2147 | 6.99 | 21.96 | 0.97 |
| 13 | 72 | 1010 | 2.61 | 4.21 | 1.24 |
| 13 | 73 | 1024 | 2.43 | 8.16 | 1.40 |
| 13 | 74 | 1038 | 2.31 | 7.16 | 4.28 |
| 14 | 68 | 1022 | 3.52 | 3.77 | 1.38 |
| 14 | 69 | 1037 | 5.51 | 9.18 | 1.65 |

At depth 32, both 63 and 64 readers already exceed 1,024 publications.
Adding one reader takes the four-worker median from 4.76 to 18.91 ms.
Every trial at 64 took longer than every trial at 63 (17.81–22.28 ms
versus 4.57–6.27 ms). At depth 13 the increase comes at 73 readers,
exactly 1,024 publications. At depth 14 it moves to 69 readers. This is consistent
with scheduling overhead for many small levels. The runner records
the requested worker count, not the number used at each level.

The earlier `four` batch also measured 64 readers at depth 32. Its
median was 12.80 ms. Absolute times varied between captures. The
`step4` table control, which avoids publishing the unused chains on
edit, stayed under 1 ms at every measured width.
## Where to look

[Implicit intersection](../../crates/calc-fml/src/eval/refops.rs#L125)
reduces a reference to the cell at the formula's position. The
[compiled plan](../../crates/calc-fml/src/eval/refops.rs#L142) identifies
a reference followed by an explicit intersection or ThisRow instruction.
When recording [prerequisites](../../crates/calc-engine/src/recalc.rs#L4628),
DNA narrows such a reference to the reader's row only if
[the table data bounds match](../../crates/calc-engine/src/recalc.rs#L4660).
Otherwise the dependency can cover the full rectangle. This predicts
the single-row boundary change in the table tests. Timing alone does
not establish how much of each phase is spent on that code path.

## Checks and reproduction

The 816 paired trials covered 272 batch settings with 267
distinct combinations of shape and size. The four-worker replay added
195 DNA trials. Regenerated files matched the hashes used across engines
and worker counts. Every B result matched its row number plus A1 after
each calculation, edit, restoration and repeat. Excel checked the next
cell was blank. DNA also checked the saved values after reopening and
again after recalculation. The publication counts were consistent across
all three edits and all three trials for each configuration. No navigation
was timed in this round.

* Windows, checkout `39a2e473e`. Reused the optimized native
  perf build from `fc47beb6d` with identical engine and harness
  sources. Executable SHA-256
  `BFEDA062E98292D2E21FF1F87956E9422709EE0D442EA493DB30B1729D96B922`.
  DNA used a fresh process per trial. First calculation excludes import.
  Edit times include dispatch, calculation and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Open can
  include calculation and disk access. A warm-up CalculateFull preceded
  the timed full calculation. Excel times include COM calls.
* Workbook generation and value checks are outside calculation timers.
  The CSV gives microseconds and bytes. DNA peak private memory reached
  51.2 MiB including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
Each batch can run separately after defining the function. These commands
start a guarded private Excel session per paired batch. The capture used
one guarded session for the first 14 batches and another for the
additional scheduling tests.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-ImplicitBatch($Id,$N,$M,$Shapes){
    ./tools/scale-suite/run.ps1 -Implicit -Shapes $Shapes -Readers $N -Inputs $M `
        -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/implicit-$Id"
}
Invoke-ImplicitBatch border '128' '2,256' 'at-outside-right-chain32,at-outside-right-table-chain32,at-outside-right-minus-chain32,at-outside-right-extra-chain32,at-outside-right-over-chain32,at-outside-right-under-chain32,at-outside-right-trim-chain32,point-outside-right-chain32,point-outside-right-table-chain32'
Invoke-ImplicitBatch readers '8,64,256,512' '64' 'point-outside-right-chain32,at-outside-right-chain32,at-outside-right-table-chain32,at-outside-right-extra-chain32,legacy-outside-right-chain32'
Invoke-ImplicitBatch depth '128' '64' 'at-outside-right-chain1,at-outside-right-chain2,at-outside-right-chain4,at-outside-right-chain8,at-outside-right-chain16,at-outside-right-chain32,at-outside-right-chain64,at-outside-right-chain128,at-outside-right-table-chain1,at-outside-right-table-chain2,at-outside-right-table-chain4,at-outside-right-table-chain8,at-outside-right-table-chain16,at-outside-right-table-chain32,at-outside-right-table-chain64,at-outside-right-table-chain128'
Invoke-ImplicitBatch method '128' '64' 'legacy-outside-right-table-chain16,at-outside-right-table-chain16,marked-outside-right-table-chain16,index-outside-right-table-chain16,abs-outside-right-table-chain16,field-outside-right-table-chain16,this-outside-right-table-chain16,name-outside-right-table-chain16,point-outside-right-table-chain16,marked-outside-right-chain16,column-outside-right-chain16'
Invoke-ImplicitBatch hit '16,256' '32' 'at-inside-right-chain32,at-inside-right-table-chain32,at-inside-right-extra-chain32,at-inside-right-trim-chain32,point-inside-right-chain32,legacy-inside-right-chain32,field-inside-right-table-chain32,this-inside-right-table-chain32,index-inside-right-chain32'
Invoke-ImplicitBatch place '128' '1,2048' 'at-outside-left-chain16,at-outside-right-chain16,at-outside-other-chain16,legacy-outside-left-chain16,legacy-outside-right-chain16,legacy-outside-other-chain16,point-outside-left-chain16,point-outside-right-chain16,point-outside-other-chain16'
Invoke-ImplicitBatch ends '256' '256' 'at-last-right-chain16,at-last-right-u1-chain16,at-last-right-u2-chain16,at-last-right-u4-chain16,at-last-right-u8-chain16,at-last-right-u16-chain16,at-last-right-u32-chain16,at-last-right-u64-chain16,at-last-right-u128-chain16,at-last-right-u256-chain16,at-last-right-trim-chain16,at-last-right-table-chain16,at-outside-right-u256-chain16'
Invoke-ImplicitBatch width '128' '1,16,256,4096' 'at-outside-right-chain16,at-outside-right-trim-chain16,at-outside-right-table-chain16,point-outside-right-chain16,at-last-right-chain16'
Invoke-ImplicitBatch work '128' '128' 'at-outside-right-via0,at-outside-right-via16,at-outside-right-via256,at-outside-right-via2048,at-outside-right-table-via2048,point-outside-right-via2048,at-live-right-via2048'
Invoke-ImplicitBatch input '64' '16,512' 'at-live-right-chain16,at-head-right-chain16,at-tail-right-chain16,at-pad-right-chain16,at-cold-right-chain16,at-values-right-chain16,at-blank-right-chain16,at-spill-right-chain16,at-tail-right-table-chain16,point-tail-right-chain16'
Invoke-ImplicitBatch spill '256' '16,4096' 'at-spill-right,anchor-spill-right,point-spill-right,legacy-spill-right,hash-spill-right,index-spill-right,marked-spill-right'
Invoke-ImplicitBatch direct '512' '256,2048' 'point-live-right,at-live-right,at-live-right-table,legacy-live-right,index-live-right,at-live-right-u256,legacy-live-other,at-values-right-u256'
Invoke-ImplicitBatch short '64' '1,2,3' 'at-outside-right-table-chain8,at-outside-right-under-chain8,at-outside-right-minus-chain8,at-outside-right-over-chain8,at-outside-right-extra-chain8,at-outside-right-chain8'
Invoke-ImplicitBatch grid '16,64,256' '2' 'at-outside-right-chain4,at-outside-right-chain16,at-outside-right-chain64,at-outside-right-table-chain4,at-outside-right-table-chain16,at-outside-right-table-chain64'
Invoke-ImplicitBatch step '62,63,64,65,68,69,72,73,74' '64' 'at-outside-right-chain13,at-outside-right-chain14,at-outside-right-chain32,at-outside-right-table-chain32,point-inside-right-chain32'
./tools/scale-suite/run.ps1 -Implicit -Shapes 'point-outside-right-chain32,at-outside-right-chain32,at-outside-right-table-chain32,at-outside-right-extra-chain32,legacy-outside-right-chain32' -Readers '8,64,256,512' -Inputs '64' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/implicit-four
./tools/scale-suite/run.ps1 -Implicit -Shapes 'at-outside-right-chain13,at-outside-right-chain14,at-outside-right-chain32,at-outside-right-table-chain32,point-inside-right-chain32' -Readers '62,63,64,65,68,69,72,73,74' -Inputs '64' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/implicit-step4
```
