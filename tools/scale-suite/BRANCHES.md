# An unused reference can make a total about 100 times slower

Changing one unselected branch of IF from 0 to a reference to the
total took DNA's median repeat edit from **6.90 ms to 684.88 ms**
with 2,048 sources. Excel went from **3.01 ms to 3.20 ms**. A
separate run showed an even larger difference. Moving the total
below the same sources removed most of the cost.

The effect is visible with only 192 formulas. In one inactive SUM,
changing `B1:B1` to `B1:B64` took DNA from 6.36 ms to 256.18 ms.
Excel went from 1.95 ms to 2.72 ms.

[Generator](branches.ps1) · [Shapes and limits](README.md#conditional-chains-and-totals) · [Medians and ranges](branches-39161c37a.csv)

## A minimal example

Set A1 to 1. In B1, B2 and B3 respectively enter the following and
fill B3 down through B1025. Each B cell should show its row plus A1.

```excel
=SUM(B2:B1025)-525824-1023*$A$1+ROW()
=IF($A$1=3,B1,ROW()+$A$1)
=B2+1
```

Change A1 to 2, restore 1, then change it to 2 again. The IF in B2
always selects the row calculation. Its other branch points to the
total. For the closest control replace just that B1 reference with 0.
Both versions read exactly the same values on the paths they use.

Here are median repeat edits in ms for that plain chain with 1,024
sources. The four-worker runs used the original files. Forward starts
at the top. Straight is the same chain without the reference back to
the total. Backward starts at the bottom. After puts the total below
the chain.

| Case | DNA 1 worker | DNA 4 workers | Excel |
| --- | ---: | ---: | ---: |
| sum-before-forward-plain | 201.54 | 187.81 | 2.70 |
| sum-before-straight-plain | 3.19 | 3.52 | 2.07 |
| sum-after-forward-plain | 3.39 | 5.55 | 2.28 |
| sum-before-backward-plain | 13.44 | 16.76 | 2.67 |
| average-before-forward-plain | 209.60 | 198.95 | 2.56 |
| average-before-straight-plain | 3.06 | 2.84 | 2.41 |

## How the cost grows

For the main comparison, every later step also has the same IF guard
with 0 on its unused path, for example `=IF($A$1=3,0,B2+1)`. Only
the first source can mention the total. These are repeat edits in ms
from the single batch through 512 sources and the ramp batch above it.

| Sources | DNA no link | DNA unused link | Excel no link | Excel unused link |
| --- | ---: | ---: | ---: | ---: |
| 64 | 0.38 | 1.94 | 3.66 | 3.11 |
| 256 | 0.95 | 12.10 | 4.07 | 2.52 |
| 512 | 1.41 | 38.22 | 3.53 | 3.80 |
| 768 | 2.32 | 98.60 | 2.02 | 2.23 |
| 1,024 | 3.76 | 152.93 | 2.30 | 2.46 |
| 1,280 | 4.26 | 239.31 | 2.56 | 2.61 |
| 1,536 | 6.44 | 396.18 | 4.21 | 2.83 |
| 1,792 | 4.93 | 498.34 | 2.78 | 3.06 |
| 2,048 | 6.90 | 684.88 | 3.01 | 3.20 |

Doubling the chain from 1,024 to 2,048 sources took 4.48 times as
long with the unused reference and 1.84 times as long without it.
Timing varied between batches. Across the two runs at 2,048 sources,
the fastest repeat with the link took 518.17 ms and the slowest
without it took 10.05 ms. Every write published 2,049 correct results.

The large batch also tested 2,048 sources with two more controls.
Dispatch for the slow repeat took 1.36 ms. The cost also appears on
full recalculation, without an edit.

| Case | DNA full ms | Edit ms | Restore ms | Repeat ms | Excel repeat ms | DNA peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| sum-before-straight | 9.10 | 10.62 | 11.14 | 8.68 | 5.87 | 9.73 |
| sum-before-forward | 817.73 | 910.10 | 1122.69 | 1091.94 | 4.07 | 12.42 |
| sum-before-backward | 56.38 | 58.29 | 56.74 | 48.30 | 3.88 | 20.75 |
| sum-after-forward | 13.22 | 12.28 | 12.43 | 11.30 | 4.10 | 10.00 |

## Which part of the formula matters

The inactive batch keeps 1,024 sources and the top total. A literal
false condition, a fixed CHOOSE index and an IFERROR fallback all
leave the expensive reference in the formula. INDIRECT names the
same total inside the unselected branch. Mid and end move the unused
reference to a different source row.

| Case | DNA full ms | Edit ms | Restore ms | Repeat ms | Excel repeat ms | DNA peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| sum-before-straight | 5.22 | 6.26 | 4.42 | 5.06 | 4.26 | 6.54 |
| sum-before-forward | 198.39 | 214.33 | 197.54 | 247.58 | 3.49 | 8.04 |
| sum-before-forward-constant | 236.11 | 216.13 | 190.99 | 211.27 | 2.58 | 7.71 |
| sum-before-forward-choose | 221.69 | 218.88 | 243.06 | 240.28 | 5.55 | 8.12 |
| sum-before-forward-iferror | 255.38 | 258.65 | 245.26 | 220.73 | 2.55 | 8.04 |
| sum-before-forward-indirect | 5.67 | 5.97 | 5.23 | 5.39 | 2.61 | 6.71 |
| sum-before-forward-mid | 155.96 | 165.96 | 188.37 | 158.09 | 3.39 | 7.38 |
| sum-before-forward-end | 4.74 | 5.61 | 5.36 | 5.27 | 2.80 | 6.75 |

Changing which cells the summary actually reads matters too. These
are repeat edits in ms for the operation batch at 1,024 sources. First and last use
INDEX over the entire source range. Point refers directly to the last
cell and size uses ROWS. Only the first three operations below need
to consume values throughout the range.

| Summary | DNA no link | DNA unused link | Excel no link | Excel unused link |
| --- | ---: | ---: | ---: | ---: |
| average | 5.44 | 301.07 | 3.69 | 3.76 |
| max | 4.83 | 172.20 | 2.86 | 4.57 |
| count | 5.02 | 133.98 | 2.85 | 5.14 |
| first | 3.35 | 5.10 | 2.90 | 4.71 |
| last | 4.13 | 4.84 | 3.57 | 2.15 |
| point | 5.06 | 4.46 | 3.38 | 4.53 |
| size | 4.56 | 5.97 | 3.94 | 2.73 |

## Widen one unused reference

Keep 64 SUM formulas above the same chain, then replace the inactive
branch of the first source with a SUM of the first K summaries.
No other formula mentions the summaries. For example, with K = 8,
B65 is `=IF($A$1=3,SUM(B1:B8),ROW()+$A$1)`. All rows below this
just add one to their predecessor. Median repeat edits in ms follow.

| Summaries in inactive SUM | DNA 64 rows | DNA 128 rows | Excel 64 rows | Excel 128 rows |
| --- | ---: | ---: | ---: | ---: |
| 1 | 2.19 | 6.36 | 3.39 | 1.95 |
| 2 | 4.14 | 9.06 | 1.62 | 2.13 |
| 4 | 5.78 | 13.56 | 1.62 | 1.45 |
| 8 | 11.54 | 30.58 | 1.84 | 1.41 |
| 16 | 19.02 | 59.72 | 2.54 | 2.29 |
| 32 | 40.87 | 113.24 | 1.93 | 1.78 |
| 64 | 90.63 | 256.18 | 2.35 | 2.72 |

Now let that one unused branch mention every summary. Change the
number of sources and summaries independently, and swap which block
appears first. The fan batch holds the live calculation constant for
each above/below comparison. Times are repeat edits in ms.

| Sources × summaries | DNA above | DNA below | Excel above | Excel below |
| --- | ---: | ---: | ---: | ---: |
| 64 × 16 | 26.36 | 0.73 | 1.52 | 1.61 |
| 128 × 16 | 69.79 | 0.83 | 2.23 | 1.53 |
| 256 × 16 | 200.89 | 1.64 | 1.89 | 1.99 |
| 256 × 4 | 47.96 | 1.05 | 2.81 | 1.70 |
| 256 × 1 | 12.13 | 1.36 | 1.53 | 1.50 |

A separate test uses independent sources, each with an inactive
reference to all 64 summaries. At 128 sources, moving the summaries
from above to below took DNA from 264.91 to 2.47 ms. Referring to
only the first summary from each source took 6.44 ms with the
summaries still above. Excel took 2.79, 1.23 and 1.75 ms respectively.

Position matters even with the same number of references. With one
total above 512 independent sources, adding the unused reference to
the first 256 took 17.30 ms in DNA. Putting it in the last 256 took
48.24 ms. Alternating rows took 37.09 ms.

## Reverse the selected direction on the same sheet

The switch formulas change the dependency direction when A1 changes.
Only the first source has the extra unselected reference to the
summary. Switchback reverses which input requests each direction.
Switchopen removes the summary reference. There are 1,024 sources.

| Case | DNA full ms | Edit ms | Restore ms | Repeat ms | Excel repeat ms | DNA peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| sum-before-switch | 150.13 | 27.47 | 193.63 | 26.27 | 3.54 | 11.71 |
| sum-before-switchback | 24.92 | 170.78 | 19.48 | 177.51 | 3.14 | 11.65 |
| sum-before-switchopen | 5.11 | 25.69 | 5.39 | 24.59 | 2.95 | 11.19 |
| sum-after-switch | 5.93 | 29.48 | 6.05 | 28.67 | 3.18 | 11.22 |
| sum-after-switchback | 21.61 | 5.31 | 23.69 | 6.18 | 3.49 | 11.40 |
| sum-after-switchopen | 9.42 | 34.05 | 7.15 | 26.31 | 3.47 | 11.29 |

With the total above, restoring A1 was expensive in switch. The other
two writes were expensive in switchback. Moving the total below or
removing the reference changed that pattern.

The tall batch removes the summary entirely. Here 4,096 formulas
form one chain. Ring adds a single unused reference from the starting
cell to the final one. Loop adds unused links between all neighbors.
Flip changes direction on each edit.

| Case | DNA full ms | Edit ms | Restore ms | Repeat ms | Excel repeat ms | DNA peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| line-up | 12.96 | 14.40 | 13.19 | 15.62 | 2.78 | 14.51 |
| ring-up | 124.18 | 77.51 | 101.39 | 86.26 | 2.76 | 29.01 |
| loop-up | 117.20 | 112.15 | 104.79 | 104.20 | 6.41 | 36.44 |
| ring-down | 18.09 | 19.51 | 24.18 | 19.57 | 2.20 | 14.43 |
| flip-down | 18.94 | 119.71 | 28.87 | 134.75 | 8.55 | 34.13 |
| flip-up | 121.19 | 23.60 | 109.20 | 19.56 | 7.92 | 35.68 |

## Where to look

The selected references have a valid calculation order at both values
of A1. The formula text also contains a path from the total back to
itself. Three pieces of the measured source help explain the timings.

1. [Scheduling](../../crates/calc-engine/src/recalc.rs#L6311)
   identifies strongly connected groups of formulas. The scheduler
   [sorts members by cell position](../../crates/calc-engine/src/recalc.rs#L6519).
   The total can therefore be considered before its inputs.
2. [Reading an area](../../crates/calc-engine/src/read.rs#L3032)
   records the first producer that is still uncomputed.
   [Deferral](../../crates/calc-engine/src/recalc.rs#L8154) records a
   wait on that producer. When its value becomes available the
   [waiting formula becomes ready again](../../crates/calc-engine/src/recalc.rs#L8612).
3. A [SUM over one area](../../crates/calc-func/src/catalogue/aggregate.rs#L93)
   can reuse a finished sum. If it retries after each additional
   row, it may instead read prefixes of length 1, 2, 3 and so on.
   That would give quadratic work for one total. Moving the total
   last or making the first row wait for the last changes how many
   inputs can already be ready at the first successful read.

This is a hypothesis from the code and scaling controls. Publication
counts measure finished formulas. They do not count attempts, and
the benchmark does not instrument intermediate reads.

## Measurement and reproduction

Sixteen batches, 295 distinct settings, 912 paired trials and 54
four-worker DNA replays. Each table reports medians of three trials per
point. The Windows `perf` build from `779a7e586` was reused on
checkout `39161c37a`. The measured paths were unchanged. Harness SHA-256
`ACC9E98F8A8E289BC59A373699E80B62F8F3AF9E0A111535E1480CC065FF3CE1`.
DNA requested one worker except in the four-worker replay. Excel
16.0 build 20729 reported 16 threads. One guarded private session
opened byte-identical copies of the native fixtures in batch order.
The reproduction commands start a fresh session per paired batch.

Both engines checked every B value after each calculation. DNA also
checked publication counts, save and reopen, and Excel checked the
first blank below B. A separate pass verified hashes, formula XML,
the expected results and the medians. The CSV separates open, first
calculation or Excel warmup, full, edits, DNA dispatch, save and
process peaks. Excel can calculate during open. Edit times include
calculation and publication, plus COM for Excel. Generation and checks
are outside those times. Peak private memory is for the lifetime of
the DNA process, including import, checks and save. Compare trends
within each engine given the different call boundaries and thread
settings. Excel memory and navigation are outside this test.

Run in PowerShell 7 at the repository root with fresh output folders.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-BranchBatch($Batch,$Depth,$Chains,$Shapes) {
    ./tools/scale-suite/run.ps1 -Branches -Depth $Depth -Chains $Chains -Shapes $Shapes -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/branches-$Batch"
}
Invoke-BranchBatch single '64,256,512,1024' '1' 'sum-before-forward,sum-before-straight,sum-before-backward,sum-before-reverse,sum-after-forward,sum-after-straight,sum-after-backward,sum-after-reverse'
Invoke-BranchBatch large '2048' '1' 'sum-before-forward,sum-before-straight,sum-after-forward,sum-before-backward'
Invoke-BranchBatch inactive '256,1024' '1' 'sum-before-forward,sum-before-forward-constant,sum-before-forward-iferror,sum-before-forward-choose,sum-before-forward-indirect,sum-before-forward-mid,sum-before-forward-end,sum-before-straight'
Invoke-BranchBatch operation '128,1024' '1' 'max-before-forward,max-before-straight,average-before-forward,average-before-straight,count-before-forward,count-before-straight,point-before-forward,point-before-straight,first-before-forward,first-before-straight,last-before-forward,last-before-straight,size-before-forward,size-before-straight'
Invoke-BranchBatch width '32,128,256' '1,4,16' 'sum-before-open,sum-before-all,sum-before-star'
Invoke-BranchBatch placement '512' '1' 'sum-before-one,sum-before-edge,sum-before-early,sum-before-late,sum-before-even,sum-before-open,sum-before-all,sum-before-star,sum-after-one,sum-after-edge,sum-after-early,sum-after-late,sum-after-even,sum-after-open,sum-after-all,sum-after-star'
Invoke-BranchBatch many '128' '8,64' 'sum-before-open,sum-before-all,sum-before-star,sum-after-open,sum-after-all,sum-after-star'
Invoke-BranchBatch variants '256' '8' 'max-before-open,max-before-all,count-before-open,count-before-all,last-before-open,last-before-all'
Invoke-BranchBatch direction '64,1024' '1' 'line-down,line-up,guard-down,guard-up,loop-down,loop-up,ring-down,ring-up,flip-down,flip-up,flat-down,flat-up,pair-down,pair-up,split-down,split-up'
Invoke-BranchBatch independent '64' '4,32' 'guard-down,guard-down-stride,guard-up,guard-up-stride,loop-down,loop-down-stride,loop-up,loop-up-stride,ring-down,ring-down-stride,ring-up,ring-up-stride,flip-down,flip-down-stride,flip-up,flip-up-stride'
Invoke-BranchBatch tall '4096' '1' 'line-up,ring-up,loop-up,ring-down,flip-down,flip-up'
Invoke-BranchBatch plain '128,512,1024' '1' 'sum-before-forward-plain,sum-before-straight-plain,sum-after-forward-plain,sum-before-backward-plain,average-before-forward-plain,average-before-straight-plain'
Invoke-BranchBatch turn '128,512,1024' '1' 'sum-before-switch,sum-before-switchback,sum-before-switchopen,sum-after-switch,sum-after-switchback,sum-after-switchopen'
Invoke-BranchBatch ramp '768,1024,1280,1536,1792,2048' '1' 'sum-before-straight,sum-before-forward'
Invoke-BranchBatch span '64,128' '64' 'sum-before-forward-span1,sum-before-forward-span2,sum-before-forward-span4,sum-before-forward-span8,sum-before-forward-span16,sum-before-forward-span32,sum-before-forward-span64,sum-before-straight-plain,sum-after-forward-span'
Invoke-BranchBatch fan '64,128,256' '1,4,16' 'sum-before-forward-span,sum-after-forward-span,sum-before-straight-plain'
./tools/scale-suite/run.ps1 -Branches -Shapes 'sum-before-forward-plain,sum-before-straight-plain,sum-after-forward-plain,sum-before-backward-plain,average-before-forward-plain,average-before-straight-plain' -Depth '128,512,1024' -Chains '1' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/branches-four
```
