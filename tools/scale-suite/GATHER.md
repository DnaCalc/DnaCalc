# XMATCH pays for a fallback even when every key is in the first two cells

One B1 formula issues 512 lookups against 16,384 sorted numbers. It asks
only for 2 and 4. Changing the match option from exact to exact or next
smaller took DNA from **5.62 ms to 791.16 ms** on successive edits, a
141× difference. Excel took **1.94 and 2.01 ms**. The requested keys and
the positions returned by XMATCH were identical throughout.

[Generator](gather.ps1) · [Layouts and checks](README.md#many-searches-in-one-spill) · [Medians and ranges](gather-9a935e5e5.csv)

## Change just the match mode inside XMATCH

Put the even numbers 2 through 32,768 in C1:C16384. Change A1 from 1
to 2, back to 1, then to 2 again. This is `mode-range-edge-vector`
in the large batch. The final addition makes the output change on
every edit, so the checks can detect stale results.

```excel
=SEQUENCE(512)+2*XMATCH(2*(MOD(SEQUENCE(512)-1,2)+1),C1:C16384,1-$A$1,1)-2*(MOD(SEQUENCE(512)-1,2)+1)+$A$1
```

DNA took 1,066 ms on the first edit. On the repeat the three samples
spanned 692–1,075 ms, with median dispatch of 0.25 ms. Allowing the
next smaller match throughout also cost 715 ms on repeat, against
4.98 ms for exact alone and 7.22 ms with binary search on these
sorted inputs.

## Change the keys as well

In the modes batch, use 256 queries and 8,192 entries. The
`switch-range-edge-vector` formula uses keys 2 and 4 at A1 = 1, then
4 and 6 at A1 = 2. Restore and repeat took 2.35 and 162.28 ms in DNA,
1.44 and 1.40 ms in Excel.

Keep the mode fixed through the same edits. The table shows repeated
edit medians in ms from the modes batch. Vector passes all keys together.
MAP runs a separate search inside a lambda per key. Reverse variants
mirror the queries to the final three positions.

| Search | DNA vector | DNA MAP | Excel vector | Excel MAP |
| --- | ---: | ---: | ---: | ---: |
| XMATCH exact | 2.70 | 2.89 | 1.69 | 2.39 |
| XMATCH exact or next smaller | 139.70 | 146.83 | 1.31 | 1.90 |
| XMATCH exact or next larger | 152.21 | 150.90 | 1.73 | 1.51 |
| XMATCH exact or next smaller, binary | 3.61 | 5.07 | 1.83 | 1.75 |
| XMATCH exact, reverse | 6.52 | 6.30 | 1.94 | 1.73 |
| XMATCH exact or next smaller, reverse | 112.93 | 158.70 | 1.31 | 1.87 |
| XLOOKUP exact | 2.45 | 3.26 | 1.93 | 2.42 |
| XLOOKUP exact or next smaller | 126.54 | 123.31 | 1.66 | 1.69 |

For forward XMATCH in MAP, DNA took 135.13–164.27 ms with next smaller
allowed and 2.77–3.52 ms with exact alone. Dispatch medians were 0.12
and 0.14 ms. The lifetime private memory peaks were 6.98 and 6.79 MiB.

The growth batch varies search count independently of table length.
The next smaller option makes the cost grow along both axes even though
no hit moves farther from the start. Repeated edit medians are in ms.

| Table rows | DNA 64 lookups | DNA 256 | DNA 512 | DNA 512, exact only | Excel 512, next smaller |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 512 | 2.44 | 11.07 | 23.61 | 5.43 | 1.97 |
| 2,048 | 9.34 | 32.09 | 63.04 | 5.50 | 2.07 |
| 8,192 | 50.19 | 131.09 | 281.63 | 5.70 | 2.03 |

At 512 lookups, extending the table by 16× made the DNA edit 11.9×
as costly with next smaller and 1.05× with exact matching alone.

### Change only the match option or only whether the keys exist

In the conditions batch, use 128 queries over 4,096 numbers and pass
them together. The output always changes by one with A1.

* Keep the keys at 2 and 4. Change only the match mode inside XMATCH
  (`mode-range-edge-vector`). Restore and repeat took 1.42 and 35.41 ms
  in DNA, 1.64 and 2.23 ms in Excel.
* Keep match mode −1. Ask for 2 and 4 on restore, then 3 and 5 on
  repeat (`toggle-range-edge-vector`). The positions returned are
  unchanged. DNA took 49.23 and 53.95 ms. Excel took 1.43 and 29.37 ms.
  Excel paid the larger cost when both keys were missing.
* Always ask for 3 and 5. On repeat the forward search took 44.42 ms
  in DNA and 28.41 ms in Excel. Using binary search on the sorted data
  brought those down to 1.99 and 1.87 ms.

## Exact XMATCH also slows when the search starts at the other end

Mirror each key so a reverse search meets it just as soon as the
forward search would. Use only exact matches. For 512 queries passed
together, the direction batch gave these repeated edit medians in ms.

| LET source | Length | DNA forward | DNA reverse | Excel forward | Excel reverse |
| --- | ---: | ---: | ---: | ---: | ---: |
| Range + 0 | 256 | 5.58 | 7.33 | 1.79 | 1.94 |
| Range + 0 | 8,192 | 12.34 | 125.18 | 2.11 | 2.68 |
| Twice SEQUENCE | 256 | 4.46 | 8.09 | 2.04 | 1.66 |
| Twice SEQUENCE | 8,192 | 14.89 | 127.74 | 2.58 | 2.33 |

With 8,192 generated entries, the reverse samples took 104.65–136.01 ms
in DNA, versus 13.10–18.81 ms forward. The formula never reads column C
in that pair. Keeping the numbers in a direct worksheet range instead
also changes the result. For 256 queries over 8,192 cells in the modes
batch the reverse and forward medians were 6.52 and 2.70 ms.

## MATCH, VLOOKUP and LOOKUP over an array bound once

Put the sorted even numbers 2 through 8,192 in C1:C4096. This is
`match-array-vector` in B1, written with Excel function names.

```excel
=LET(src,C1:C4096+0,SEQUENCE(512)+2*MATCH(2*(MOD(SEQUENCE(512)-1,4095)+$A$1),src,1)-2*(MOD(SEQUENCE(512)-1,4095)+$A$1)+$A$1)
```

MATCH should return the exact position in the table for every key.
Removing the `+0` leaves the same numbers in a reference. All the following
cases use 512 queries in one array argument. In the methods batch, the
median time for the repeated edit was as follows, in milliseconds.

| Search | DNA reference | DNA array | Excel reference | Excel array |
| --- | ---: | ---: | ---: | ---: |
| MATCH, type 1 | 7.77 | 63.22 | 2.20 | 2.05 |
| LOOKUP | 6.54 | 60.59 | 2.69 | 2.76 |
| VLOOKUP, approximate | 7.52 | 57.62 | 2.28 | 2.45 |
| XMATCH, binary | 7.53 | 8.25 | 1.89 | 1.96 |
| XLOOKUP, binary | 7.86 | 10.46 | 2.57 | 2.28 |
| INDEX at the known position | 4.16 | 7.49 | 1.61 | 1.67 |

For MATCH the three DNA array samples took 50.96–76.86 ms against
6.44–9.45 ms for the reference. Median dispatch took 0.14 and 0.16 ms.
Lifetime peaks were similar at 5.41 and 5.30 MiB.

The choice of formula also changes the comparison with Excel. Using MAP
to issue the 512 searches individually against that same array took
61.82 ms in DNA and 34.61 ms in Excel. At 1,024 queries and 4,096 inputs
in the surface batch, MAP with MATCH took 117.29 ms in DNA and 67.74 ms
in Excel. Excel also slowed with MAP for binary XMATCH, at 66.14 ms,
whereas DNA took 17.92 ms. The vector form isolates the extra cost of
MATCH more clearly.

The synth batch replaces the table with twice SEQUENCE and passes all
keys together. With 512 queries, increasing the generated table from
512 to 2,048 to 8,192 entries took DNA MATCH from 11.46 to 28.75 to
162.14 ms. Binary XMATCH took 4.76, 7.29 and 13.94 ms. At the largest
size INDEX took 13.81 ms and Excel MATCH took 2.23 ms.

## Where to look

These three effects have a common candidate in
[Line::held](../../crates/calc-func/src/catalogue/lookup.rs#L495).
It scans the line and builds a vector of positions and cloned values
before the search. The control paths can avoid that work.

* [XMATCH linear search](../../crates/calc-func/src/catalogue/lookup.rs#L1034)
  takes an early path for ordinary forward exact matches. With either
  nearest match option, it builds the list even when the first entry
  will satisfy the exact check. An actual miss can require examining
  the whole unsorted line to decide which other value is nearest.
* A reverse exact query can use an [index on a worksheet area](../../crates/calc-func/src/catalogue/lookup.rs#L738).
  An array cannot use that index. The reverse walk starts after the list
  has been built.
* [Approximate MATCH and related searches](../../crates/calc-func/src/catalogue/lookup.rs#L847)
  probe a worksheet area on demand but build the list for an array
  before bisecting. [Binary XMATCH](../../crates/calc-func/src/catalogue/lookup.rs#L1130)
  probes individual positions in either source.

For N searches of M numbers, rebuilding that list per search would add
work proportional to N × M even for an early hit or a binary search.
The timings and code support this explanation. The suite does not count
allocations or instrument the search loop.

## Reproduction and limits

Windows with one DNA worker. Reused the verified optimized native
[perf build](https://github.com/DnaCalc/DnaCalc/commit/a7b7431a844227367dad3d08ea6b8e28ea4beee8)
at [checkout 9a935e5e5](https://github.com/DnaCalc/DnaCalc/commit/9a935e5e59657b909d147062bec052d977bf26c2).
Lookup code and benchmark worker were unchanged. These cases use dense
numeric tables, explicit modes and no blank arguments. Excel 16.0 build
20729 reported 16 calculation threads. Each batch used a fresh guarded
Excel session. Both engines received the same generated files.

Nine batches covered 186 distinct configurations and 567 paired trials.
Every result check passed. Times are medians of three trials per point
on a shared machine. Compare trends within an
engine. Excel automatic edits include COM. DNA times include dispatch,
calculation and publication. The CSV separates dispatch, open, first
calculation or Excel warmup, full calculation, each write, DNA save and
process peaks. Excel can calculate at open. DNA process peaks span import, calculation,
checks and saved-file work. File generation ran separately.
No Excel memory or navigation measurements here. All B results were
checked outside the timings after each calculation and edit. DNA also
checked the saved cache and recalculation after reopening.

From the repository root in PowerShell 7, use a fresh folder per batch.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-GatherBatch($Batch,$Length,$Inputs,$Shapes) {
    ./tools/scale-suite/run.ps1 -Gather -Length $Length -Inputs $Inputs -Shapes $Shapes -Runs 3 -PrivateMiB 768 -Excel -Out "target/gather-$Batch"
}
Invoke-GatherBatch edge '128' '128,1024,4096' 'forward-range-edge,forward-array-edge,reverse-range-edge,reverse-array-edge,smaller-range-edge,smaller-array-edge,last-range-edge,last-array-edge,exact-range-edge,exact-array-edge'
Invoke-GatherBatch surface '64,256,1024' '256,1024,4096' 'match-ref,match-array,binary-ref,binary-array'
Invoke-GatherBatch methods '512' '4096' 'match-array,match-array-vector,match-ref,match-ref-vector,lookup-array,lookup-array-vector,lookup-ref,lookup-ref-vector,vertical-array,vertical-array-vector,vertical-ref,vertical-ref-vector,binary-array,binary-array-vector,binary-ref,binary-ref-vector,return-array,return-array-vector,return-ref,return-ref-vector,index-array,index-array-vector,index-ref,index-ref-vector'
Invoke-GatherBatch modes '256' '8192' 'forward-range-edge,forward-range-edge-vector,smaller-range-edge,smaller-range-edge-vector,larger-range-edge,larger-range-edge-vector,floor-range-edge,floor-range-edge-vector,switch-range-edge,switch-range-edge-vector,prefer-range-edge,prefer-range-edge-vector,find-range-edge,find-range-edge-vector,reverse-range-edge,reverse-range-edge-vector,last-range-edge,last-range-edge-vector'
Invoke-GatherBatch growth '64,256,512' '512,2048,8192' 'forward-range-edge,smaller-range-edge,switch-range-edge'
Invoke-GatherBatch direction '512' '256,8192' 'forward-generated-edge,forward-generated-edge-vector,forward-array-edge,forward-array-edge-vector,reverse-generated-edge,reverse-generated-edge-vector,reverse-array-edge,reverse-array-edge-vector'
Invoke-GatherBatch synth '128,512' '512,2048,8192' 'match-generated-vector,binary-generated-vector,index-generated-vector'
Invoke-GatherBatch conditions '128' '512,4096' 'mode-range-edge,mode-range-edge-vector,gap-range-edge,gap-range-edge-vector,gapbinary-range-edge,gapbinary-range-edge-vector,toggle-range-edge,toggle-range-edge-vector'
Invoke-GatherBatch large '512' '16384' 'mode-range-edge-vector,forward-range-edge-vector,smaller-range-edge-vector,floor-range-edge-vector'
```
