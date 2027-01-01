# One vertical bar in an ID changes the cost of a lookup

In a table of 1,024 keys, one identifier used a vertical bar in place
of the letter z. Editing A1 to point 256 MATCH formulas at that key took
**708 ms** in DNA. In the companion workbook, switching away from the
exceptional key took **4.6 ms**. Excel's median edits took 5.2 and 19.8 ms
including COM. This also affects XMATCH, VLOOKUP and XLOOKUP.

[Fixture definitions](README.md#looking-up-text-identifiers-in-a-shared-table) · [141 comparisons](lookup-34f6e2fd0.csv)

## Switching the requested key

Each row searches for the ID in E before the edit and F afterwards. The
table stays fixed. The first pair of columns below uses IDs `Kz01023`
then `K|01024`. The second uses `K|01023` then `Kz01024`. In both cases
the other 1,022 rows have z. The requested position advances by one in
both workbooks. The large cost follows the separator in both directions.

| DNA, ms | Enter, full | Enter, edit | Leave, full | Leave, edit |
| --- | ---: | ---: | ---: | ---: |
| MATCH | 2.78 | 707.5 | 741.2 | 4.61 |
| XMATCH | 3.18 | 694.8 | 702.8 | 4.73 |
| VLOOKUP | 3.50 | 732.9 | 708.7 | 5.11 |
| XLOOKUP | 3.94 | 670.9 | 665.8 | 4.91 |

At 128 readers and 512 inputs, changing from z (U+007A) to the next
three characters `{`, `|` and `}` raised DNA full MATCH from 1.48 ms
to 165, 156 and 160 ms. A hyphen took 1.45 ms and é took 150 ms.
Moving the bar to the **end** of each ID still cost 168 ms against
1.38 ms with z. With 128 distinct queries, the four lookup functions
took 147–169 ms with bars and 1.38–1.98 ms with z.

## Independent changes in readers and keys

Full MATCH times in milliseconds. The requested positions are at the
end of the range. “Only requested” changes just the last two IDs to use
a bar. “Only others” keeps those two plain and changes the other IDs.

| Readers | Keys | DNA z | DNA bar | DNA only requested | DNA only others | Excel z | Excel bar |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 16 | 1,024 | 0.74 | 43.41 | 38.49 | 40.11 | 1.25 | 1.22 |
| 64 | 1,024 | 1.23 | 178.74 | 161.83 | 164.90 | 1.28 | 1.29 |
| 256 | 1,024 | 3.08 | 731.87 | 600.94 | 622.87 | 2.48 | 3.60 |
| 256 | 256 | 2.71 | 164.29 | 161.97 | 149.58 | 1.49 | 1.33 |
| 256 | 64 | 2.25 | 40.73 | 43.55 | 41.44 | 1.34 | 1.26 |

With bars, multiplying either axis by 16 raised the DNA median roughly
17–18×. This is consistent with work per reader per key. At the largest
point the three bar trials took 638–741 ms against 2.69–3.48 ms with z.
Peak private memory was 12.21 versus 4.36 MiB. The A1 edit repeated the
cost at 693 versus 3.70 ms.

The count of affected earlier rows also matters. With plain query keys
and 128 readers of 512 inputs, putting a bar in one earlier ID cost
1.86 ms, in every fourth earlier ID 41.9 ms and in all earlier IDs
153 ms. With 512 readers the [16-cell index cutoff](../../crates/calc-engine/src/lines.rs#L125)
showed no similarly large step between 15, 16, 17 and 18 keys.

## XMATCH can read the whole line for an exact first hit

A separate effect appears with ordinary z keys. Leave the lookup value
in **the first cell**, then select exact or next smaller or larger in
forward XMATCH. The answer is always position 1. The edit moves to 2.

| Keys | Readers | Exact full ms | Next smaller full ms | Next larger full ms |
| ---: | ---: | ---: | ---: | ---: |
| 64 | 128 | 1.12 | 1.90 | 2.27 |
| 1,024 | 128 | 1.24 | 9.49 | 8.74 |
| 2,048 | 128 | 1.65 | 24.66 | 24.24 |
| 8,192 | 128 | 1.34 | 91.70 | 103.85 |
| 8,192 | 32 | 0.67 | 27.22 | 34.21 |

For 128 readers of 8,192 keys, Excel full medians were 1.30, 1.15 and
2.24 ms. DNA edits were 2.51, 91.52 and 97.37 ms. The
[linear search](../../crates/calc-func/src/catalogue/lookup.rs#L1034)
[collects the line](../../crates/calc-func/src/catalogue/lookup.rs#L495)
before comparing in the two fallback modes. That path also serves reverse
exact searches when the index cannot answer. For an exact last-position
hit after editing, reverse XMATCH on 8,192 bar keys took 114 ms against
6.33 ms with z, with 128 readers. Binary XMATCH is a separate control
on sorted keys. At 512 bar keys and 128 readers it took 7.36 ms for a
full calculation against 205 ms for exact forward XMATCH.

## What the source does

[ExactKey](../../crates/calc-func/src/catalogue/lookup/index.rs#L47)
accepts text for the shared index only when every UTF-16 unit is from
space through lowercase z. U+007B, U+007C and U+007D are the next three
characters. A query outside the interval takes the
[ordinary search](../../crates/calc-func/src/catalogue/lookup.rs#L737).
There is a second cost even for a query inside it.
[LineIndex::find](../../crates/calc-func/src/catalogue/lookup/index.rs#L141)
compares earlier unindexed texts individually to preserve the first
matching position. For a reverse search the relevant texts are those
after the indexed position. This explains why changing only the requested
keys and changing only the other keys both matter.

## Reproduce

Run these from the repository root in PowerShell 7 after the
[optimized build](README.md). Each command creates its own output folder.

```powershell
$options=@{Lookup=$true; Runs=3; Threads=1; PrivateMiB=768; Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'match-plain,match-pipe,match-key,match-other' -Readers '16,64,256' -Inputs '64,256,1024'
& ./tools/scale-suite/run.ps1 @options -Shapes 'match-plain,match-pipe,match-dash,match-brace,match-close,match-accent,match-suffixplain,match-suffix,match-one,match-quarter,match-other,match-key,match-manyplain,match-many,xmatch-manyplain,xmatch-many,vlookup-manyplain,vlookup-many,xlookup-manyplain,xlookup-many,xmatch-plain,xmatch-pipe,vlookup-plain,vlookup-pipe,xlookup-plain,xlookup-pipe,binary-plain,binary-pipe' -Readers 128 -Inputs 512
& ./tools/scale-suite/run.ps1 @options -Shapes 'xmatch-headplain,xmatch-head,xmatch-plain,xmatch-pipe,reverse-headplain,reverse-head,reverse-plain,reverse-pipe,smaller-headplain,larger-headplain,smaller-plain,larger-plain,binary-pipe' -Readers 128 -Inputs '64,256,1024'
& ./tools/scale-suite/run.ps1 @options -Shapes 'match-plain,match-pipe' -Readers 512 -Inputs '15,16,17,18,32'
& ./tools/scale-suite/run.ps1 @options -Shapes 'match-enter,match-leave,xmatch-enter,xmatch-leave,vlookup-enter,vlookup-leave,xlookup-enter,xlookup-leave' -Readers 256 -Inputs 1024
& ./tools/scale-suite/run.ps1 @options -Shapes 'xmatch-headplain,smaller-headplain,larger-headplain,reverse-plain,reverse-pipe' -Readers '32,128' -Inputs '2048,8192'
```

Windows x64, revision `34f6e2fd0e47fb2889d2173fa1ee3324bf31bf4b`,
native `perf` build, one requested DNA worker. Harness SHA-256
`E62B7BD02A209F373B53D33951FC10B48A023902B79AE50B96B09D8C7C23B870`.
Excel 16.0 build 20729 reported 16 calculation threads in the guarded
private sessions. All 423 paired trials used identical hash-checked files in both engines.

Timings are medians of three trials in milliseconds. The
[CSV](lookup-34f6e2fd0.csv) includes ranges for full and edit in
microseconds. Each DNA run used a fresh process. Generation, open, answer
checks and saving are outside the calculation timers. The Excel measurements
include COM for CalculateFull after warm-up and for writing A1 with
automatic calculation. Compare growth within each engine, especially for
short calls. DNA private and working set peaks are cumulative process
measurements in bytes. Excel memory was not measured.

All results were checked as exact integers, including after the A1 edit.
Every timed DNA pass published the expected reader count and every DNA
workbook passed both saved-cache and reopened calculation checks.
