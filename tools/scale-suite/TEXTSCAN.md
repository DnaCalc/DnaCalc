# SEARCH slows sharply when the pattern ends in a brace

[Generator](textscan.ps1) · [Parameters](README.md#matching-text-with-search-and-find) · [All measurements](textscan-847225b43.csv)

Changing one character from **`z` to `{`** in both the search pattern and
the matching text raised DNA's repeat edit from **1.03 to 71.20 ms**
for eight results. Excel moved from **3.21 to 3.23 ms**. The first use
of the slower comparison in a fresh DNA process also added about 9 MiB
to peak private memory, even for a three-character string.

The tables report medians of three trials in milliseconds. N counts
results, M is the initial prefix length and K is the pattern width.
Repeat is the second edit from 1 to 2 after a restore to 1.

## Where the comparison changes

The pattern is 15 copies of `a` followed by one marker. The searched
text contains M more copies of `a` before that word. Changing A1 adds
one more `a` to the prefix, moving the answer one place. The marker
codes 121 through 125 are y, z, left brace, vertical bar and right
brace. Both strings contain just ordinary ASCII characters.

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `search-last-vector-k16-u121` | 8 | 2048 | 1.03 | 2.67 | 0.97 | 2.85 |
| `search-last-vector-k16-u122` | 8 | 2048 | 1.07 | 2.93 | 1.03 | 3.21 |
| `search-last-vector-k16-u123` | 8 | 2048 | 73.26 | 3.25 | 71.20 | 3.23 |
| `search-last-vector-k16-u124` | 8 | 2048 | 67.83 | 2.33 | 66.54 | 3.58 |
| `search-last-vector-k16-u125` | 8 | 2048 | 68.82 | 2.71 | 74.42 | 3.52 |
| `find-last-vector-k16-u122` | 8 | 2048 | 0.39 | 1.23 | 0.36 | 1.26 |
| `find-last-vector-k16-u123` | 8 | 2048 | 0.39 | 1.20 | 0.31 | 1.25 |

All three DNA repeats with a left brace took 70.09–75.33 ms. All
three with `z` took 0.95–1.05 ms. FIND gave the same positions on these
case-matched inputs and stayed below 0.4 ms at the median. FIND is
case-sensitive and has no wildcard matching.

The [SEARCH scan](../../crates/calc-func/src/ported/text_kernels.rs#L305)
tries the [first group of the pattern at successive starts](../../crates/calc-func/src/catalogue/wildcard.rs#L216).
For each unequal literal, [stretch_equal](../../crates/calc-func/src/catalogue/comparison.rs#L498)
checks whether both strings stay at or below `z`. One higher code unit
selects [comparison by sort weights](../../crates/calc-func/src/catalogue/comparison/collation.rs#L83)
for the run. The successful match can return immediately on equality.
It is the failed attempts along the way that matter here.

At M = 1,024, other final characters gave similar results in DNA.
A pound sign took 30.37 ms, é took 32.79 ms and an en dash took
38.16 ms. Moving the marker to the first character of the word still
cost 39.30 ms for a brace versus 0.45 ms for z. Changing the repeated
character instead of the marker also reproduced the effect.

## Moving the first slow comparison into a small edit

These DNA trials have just four outputs, M = 2 and K = 1. In the
static case the entire text is `{a{`. The edit changes only the
start position from 1 to 2. Starting at 1 matches immediately.
Starting at 2 first rejects the `a`, then matches at position 3.

| Case | First | Full | Edit | Restore | Repeat | Peak after first, MiB | Final peak, MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `search-last-vector-k1-u122` | 1.09 | 0.25 | 0.52 | 0.22 | 0.15 | 2.22 | 2.50 |
| `search-last-vector-k1-u123` | 33.60 | 0.25 | 0.47 | 0.18 | 0.15 | 11.50 | 11.50 |
| `search-exact-vector-k1-u123` | 1.18 | 0.29 | 0.54 | 0.22 | 0.17 | 2.23 | 2.51 |
| `search-static-vector-k1-u123` | 0.93 | 0.20 | 36.66 | 0.28 | 0.16 | 2.22 | 11.52 |
| `search-toggle-vector-k1` | 1.23 | 0.34 | 37.99 | 0.30 | 0.18 | 2.23 | 11.53 |
| `search-reverse-vector-k1` | 33.94 | 0.29 | 0.49 | 0.20 | 0.14 | 11.51 | 11.51 |
| `find-last-vector-k1-u123` | 1.11 | 0.28 | 0.53 | 0.24 | 0.18 | 2.23 | 2.51 |

That first static edit took 36.66 ms. The identical repeat took
0.16 ms. Starting directly at the match (`exact`) avoided the large
peak. Changing `z` to a brace (`toggle`) moved the peak to the edit.
Reversing that change moved it back to the first calculation. This
fits the [once-per-process sort table initialization](../../crates/calc-func/src/catalogue/comparison/sort_key.rs#L136).
The measurements cover the process and do not attribute individual
allocations or establish a leak.

With longer scans the cost persists after initialization. For the
following DNA cases N = 8, M = 2,048 and K = 16. Static starts with
a match at position 1. The next match starts at 2,049. Flip moves
the match itself from the beginning to the end. Swap reverses that
change. Gone removes the match on edit and restores it on reversal.

| Case | First | Full | Edit | Restore | Repeat | Peak after first, MiB | Final peak, MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `search-toggle-vector-k16` | 1.79 | 0.97 | 97.62 | 1.06 | 67.22 | 2.22 | 11.52 |
| `search-reverse-vector-k16` | 110.27 | 65.76 | 1.19 | 60.80 | 0.96 | 11.50 | 11.50 |
| `search-toggle-cells-k16` | 1.73 | 0.88 | 95.29 | 1.01 | 61.46 | 2.27 | 11.59 |
| `find-toggle-vector-k16` | 1.28 | 0.37 | 0.60 | 0.30 | 0.26 | 2.23 | 2.52 |
| `search-static-vector-k16-u123` | 1.05 | 0.31 | 104.50 | 0.26 | 63.09 | 2.23 | 11.52 |
| `search-flip-vector-k16-u123` | 1.07 | 0.26 | 102.14 | 0.37 | 65.49 | 2.25 | 11.52 |
| `search-swap-vector-k16-u123` | 108.55 | 67.28 | 0.58 | 60.80 | 0.28 | 11.43 | 11.43 |
| `search-gone-vector-k16-u123` | 105.68 | 66.22 | 65.05 | 62.24 | 60.71 | 11.43 | 11.43 |

## Pattern width and failed starts multiply

Each entry below is **DNA / Excel** repeat time. The first set has
128 results and uses only `a` and `b`. In `first` the pattern starts with
`b`. Every unsuccessful candidate starts with `a`. In `last` the marker
is at the far end of the pattern.

| Method | K | M = 64 | M = 256 | M = 1,024 |
| --- | ---: | ---: | ---: | ---: |
| search-first | 16 | 0.93 / 2.25 | 1.64 / 4.50 | 3.57 / 14.07 |
| search-first | 64 | 1.38 / 2.98 | 3.09 / 9.87 | 9.17 / 38.83 |
| search-first | 255 | 2.97 / 8.70 | 8.89 / 34.45 | 33.85 / 116.18 |
| search-last | 16 | 1.15 / 2.31 | 2.34 / 4.26 | 6.01 / 14.68 |
| search-last | 64 | 2.09 / 4.07 | 6.13 / 12.40 | 20.26 / 48.39 |
| search-last | 255 | 5.96 / 12.04 | 19.12 / 39.07 | 75.24 / 161.76 |
| find-first | 16 | 0.74 / 1.30 | 0.84 / 1.29 | 1.31 / 2.42 |
| find-first | 64 | 0.64 / 1.33 | 0.77 / 1.45 | 1.14 / 1.65 |
| find-first | 255 | 0.63 / 1.31 | 0.93 / 1.36 | 1.28 / 1.60 |

Even with an immediate mismatch, DNA SEARCH rises from 3.57 to
33.85 ms as K grows from 16 to 255 at M = 1,024. Its initial scan
of the character codes can traverse both runs before comparing the
first letters ignoring case. FIND stays near 1.3 ms. Excel SEARCH
also scales poorly on this input, growing from 14.07 to 116.18 ms.

Here the first character is a brace and there are eight results.

| Method | K | M = 64 | M = 256 | M = 1,024 |
| --- | ---: | ---: | ---: | ---: |
| search-first-u123 | 8 | 1.53 / 1.14 | 5.66 / 1.39 | 23.81 / 1.89 |
| search-first-u123 | 32 | 3.12 / 1.38 | 12.21 / 1.49 | 46.56 / 2.50 |
| search-first-u123 | 128 | 8.61 / 1.40 | 30.47 / 2.46 | 108.55 / 5.69 |

Increasing M and K together by 16× raised the DNA repeat from
1.53 to 108.55 ms, about 71×. Excel rose from 1.14 to 5.69 ms,
about 5×. The loop structure and measurements
suggest work proportional to readers × attempted starts × literal
width plus fixed costs. The measurements do not establish a general
complexity bound.

## Which part of the text matters

The `spot` and `stripe` cases put braces only in the text before the
match, once in the middle or every 16 characters. The pattern contains
only `a` and `b`. In the other cases below, the marker is a brace. A single
question mark just before it (`cut`) splits the literal into two runs.
Using question marks for all but the last character (`any`) leaves
just one literal. These controls match the same positions here.

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `search-stripe-vector-k15` | 8 | 1024 | 27.65 | 1.96 | 29.16 | 2.01 |
| `search-spot-vector-k16` | 8 | 1024 | 1.31 | 2.11 | 1.16 | 1.84 |
| `search-stripe-vector-k16` | 8 | 1024 | 34.94 | 2.23 | 31.08 | 2.86 |
| `search-stripe-vector-k17` | 8 | 1024 | 39.73 | 1.82 | 42.10 | 1.97 |
| `find-stripe-vector-k32` | 8 | 1024 | 0.26 | 0.96 | 0.16 | 1.12 |
| `search-last-vector-k64-u123` | 8 | 1024 | 75.06 | 3.74 | 74.09 | 3.48 |
| `search-any-vector-k64-u123` | 8 | 1024 | 8.31 | 9.67 | 9.11 | 8.71 |
| `search-cut-vector-k64-u123` | 8 | 1024 | 8.50 | 4.71 | 9.86 | 4.57 |
| `search-fold-vector-k64-u123` | 8 | 1024 | 80.54 | 4.25 | 77.26 | 4.08 |

The wildcard effect can reverse the comparison with Excel. At 16
results, M = 8,192 and K = 128, moving from a literal ending in
`b` to 127 question marks followed by `b` reduced DNA repeat time
from 43.56 to 2.04 ms. Excel rose from 78.66 to 286.35 ms. This
pattern accepts other inputs too, so the comparison applies only
to these generated strings.

## Repeated calls and long strings

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `search-last-cells-k16-u123` | 64 | 512 | 151.15 | 1.39 | 135.07 | 1.72 |
| `search-last-vector-k16-u123` | 64 | 512 | 156.32 | 4.07 | 137.73 | 5.35 |
| `search-last-map-k16-u123` | 64 | 512 | 130.98 | 5.50 | 149.13 | 4.77 |
| `search-last-once-k16-u123` | 64 | 512 | 2.51 | 1.59 | 2.24 | 1.79 |
| `search-skip-vector-k16-u123` | 64 | 512 | 0.55 | 1.27 | 0.81 | 1.56 |
| `search-vary-vector-k16-u123` | 64 | 512 | 120.03 | 3.54 | 131.01 | 4.70 |
| `find-last-vector-k16-u123` | 64 | 512 | 0.60 | 1.38 | 0.61 | 1.83 |
| `search-last-vector-k16` | 2048 | 256 | 35.95 | 57.83 | 30.63 | 67.37 |
| `search-last-once-k16` | 2048 | 256 | 3.55 | 1.45 | 3.52 | 1.64 |
| `find-last-vector-k16` | 2048 | 256 | 9.77 | 6.30 | 10.28 | 6.58 |
| `search-last-vector-k16-u123` | 4 | 16384 | 231.66 | 8.42 | 242.30 | 9.22 |
| `search-skip-vector-k16-u123` | 4 | 16384 | 0.59 | 1.82 | 0.37 | 1.49 |
| `find-last-vector-k16-u123` | 4 | 16384 | 0.79 | 2.29 | 0.74 | 2.08 |
| `search-last-vector-k1-u123` | 4 | 32765 | 131.67 | 7.23 | 129.48 | 7.08 |
| `search-exact-vector-k1-u123` | 4 | 32765 | 0.77 | 1.31 | 0.83 | 1.54 |
| `find-last-vector-k1-u123` | 4 | 32765 | 1.16 | 1.98 | 1.14 | 1.99 |

At M = 512 the DNA vector repeat rose from 8.55 ms with four readers to
137.73 ms with 64. Excel took 5.35 ms at 64. Separate cells took
135.07 ms in DNA and 1.72 ms in Excel. Searching once and adding SEQUENCE stayed near
2.3 ms. This control works because all readers ask the same question.
The `vary` case changes the start position for each reader. The
`skip` control starts at M + 1 and skips almost all failed candidates.

Requesting four DNA workers instead of one at 64 readers gave
122.57 versus 135.07 ms for separate formulas and 120.68 versus
137.73 ms for the spill. The edge batch reached 32,767 characters
after the edit and verified all four outputs through reversal and repeat.

## Pattern length and recovery

[SEARCH checks a 255-unit limit](../../crates/calc-func/src/catalogue/text_functions.rs#L208).
We check #VALUE! with ERROR.TYPE for fixed longer patterns and
continue to check the position for FIND. The grow and shrink pairs
change the pattern length between 255 and 256 on the same sheet,
using IFERROR to distinguish a successful search from an error.

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `search-first-vector-k254` | 8 | 2048 | 3.83 | 16.69 | 3.65 | 14.49 |
| `search-first-vector-k255` | 8 | 2048 | 3.99 | 17.45 | 3.60 | 14.92 |
| `search-first-vector-k256` | 8 | 2048 | 0.29 | 1.25 | 0.17 | 2.60 |
| `search-first-vector-k257` | 8 | 2048 | 0.28 | 1.13 | 0.19 | 1.44 |
| `find-first-vector-k256` | 8 | 2048 | 0.34 | 1.32 | 0.23 | 1.23 |
| `search-grow-vector-k255` | 8 | 2048 | 9.41 | 21.29 | 0.31 | 1.44 |
| `search-shrink-vector-k255` | 8 | 2048 | 0.32 | 1.16 | 9.59 | 20.23 |

## Measurement and reproduction

Windows checkout `847225b43`, perf binary from `779a7e586` with matching
calculation and benchmark paths. The reused build predates unrelated
host history and RTD changes. These workbooks use neither undo nor live
feeds. SHA-256 `ACC9E98F8A8E289BC59A373699E80B62F8F3AF9E0A111535E1480CC065FF3CE1`.

All 840 timing pairs passed across 16 batches, 280 points, 276 distinct
settings and 105 shapes. DNA requested one worker, with 63 additional
four-worker replays on the readers files. Excel 16.0 build 20729
reported 16 threads. Each DNA trial used a fresh process. The paired
Excel measurements shared one guarded private session. The commands
below start one session per batch. Use fresh output directories.

Generated macro-free files were matched by SHA-256. Every B result
must equal its row plus A1 after first and full calculation and each
edit in the sequence 1 → 2 → 1 → 2. DNA also checks publication counts,
saved values and recalculation after reopening. Excel checks for an
empty cell below the output. These checks are outside calculation times.

The CSV reports microseconds for times and bytes for memory.
It separates open, first calculation or warmup, full, edit,
restore, repeat and DNA save. DNA edit times include dispatch.
Excel includes COM overhead and opening can calculate. DNA process
peaks include verification and save. The largest private peak was
11.71 MiB. No Excel memory or navigation
measurements were taken.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-TextScanBatch($Id,$N,$M,$Shapes){
    ./tools/scale-suite/run.ps1 -TextScan -Shapes $Shapes -Readers $N -Inputs $M `
        -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/textscan-$Id"
}
Invoke-TextScanBatch boundary '8' '16,256,2048' 'search-last-vector-k16-u121,search-last-vector-k16-u122,search-last-vector-k16-u123,search-last-vector-k16-u124,search-last-vector-k16-u125,find-last-vector-k16-u122,find-last-vector-k16-u123'
Invoke-TextScanBatch alphabet '8' '1024' 'search-first-vector-k16-u122,search-first-vector-k16-u123,search-last-vector-k16-u163,search-last-vector-k16-u233,search-last-vector-k16-u8211,search-fill-vector-k16-u97,search-fill-vector-k16-u122,search-fill-vector-k16-u123,search-fill-vector-k16-u233'
Invoke-TextScanBatch width '8' '32,512' 'search-last-vector-k1-u123,search-last-vector-k2-u123,search-last-vector-k4-u123,search-last-vector-k8-u123,search-last-vector-k16-u123,search-last-vector-k32-u123,search-last-vector-k64-u123,search-last-vector-k128-u123,search-last-vector-k128-u122,find-last-vector-k128-u123'
Invoke-TextScanBatch readers '4,16,64' '512' 'search-last-cells-k16-u123,search-last-vector-k16-u123,search-last-map-k16-u123,search-last-once-k16-u123,search-skip-vector-k16-u123,search-vary-vector-k16-u123,find-last-vector-k16-u123'
Invoke-TextScanBatch edit '8' '2048' 'search-toggle-vector-k16,search-reverse-vector-k16,search-toggle-cells-k16,search-reverse-cells-k16,find-toggle-vector-k16,find-reverse-vector-k16,search-static-vector-k16-u123,search-static-cells-k16-u123,search-flip-vector-k16-u123,search-swap-vector-k16-u123,search-gone-vector-k16-u123,find-gone-vector-k16-u123'
Invoke-TextScanBatch pieces '8' '64,1024' 'search-last-vector-k64-u123,search-any-vector-k64-u123,search-cut-vector-k64-u123,search-fold-vector-k64-u123,search-first-vector-k64-u123,search-last-vector-k64-u122,search-any-vector-k64-u122,search-cut-vector-k64-u122'
Invoke-TextScanBatch marks '8' '64,1024' 'search-last-vector-k4,search-spot-vector-k4,search-stripe-vector-k4,search-spot-vector-k15,search-stripe-vector-k15,search-spot-vector-k16,search-stripe-vector-k16,search-spot-vector-k17,search-stripe-vector-k17,search-stripe-vector-k32,find-stripe-vector-k32'
Invoke-TextScanBatch ascii '16' '32,1024,8192' 'search-last-vector-k1,search-last-vector-k16,search-last-vector-k128,search-first-vector-k128,search-fold-vector-k128,search-any-vector-k128,search-skip-vector-k128,find-last-vector-k128,find-first-vector-k128'
Invoke-TextScanBatch cold '4' '2,32' 'search-last-vector-k1-u122,search-last-vector-k1-u123,search-exact-vector-k1-u123,search-static-vector-k1-u123,search-toggle-vector-k1,search-reverse-vector-k1,search-flip-vector-k1-u123,search-swap-vector-k1-u123,find-last-vector-k1-u123'
Invoke-TextScanBatch bound '8' '32,2048' 'search-first-vector-k254,search-first-vector-k255,search-first-vector-k256,search-first-vector-k257,search-first-vector-k512,find-first-vector-k255,find-first-vector-k256,find-first-vector-k512,search-grow-vector-k255,search-shrink-vector-k255,search-grow-cells-k255,search-shrink-cells-k255'
Invoke-TextScanBatch slope '8' '8,32,128,255,2048' 'search-first-vector-k8,search-first-vector-k32,search-first-vector-k128,search-first-vector-k255,find-first-vector-k255'
Invoke-TextScanBatch large '256,2048' '256' 'search-last-vector-k16,search-last-cells-k16,search-last-once-k16,search-skip-vector-k16,find-last-vector-k16'
Invoke-TextScanBatch long '4' '4096,16384' 'search-last-vector-k16,search-skip-vector-k16,search-last-vector-k16-u123,search-skip-vector-k16-u123,find-last-vector-k16-u123'
Invoke-TextScanBatch edge '4' '32764,32765' 'search-last-vector-k1-u123,search-exact-vector-k1-u123,find-last-vector-k1-u123'
Invoke-TextScanBatch cross '128' '64,256,1024' 'search-first-vector-k16,search-first-vector-k64,search-first-vector-k255,search-last-vector-k16,search-last-vector-k64,search-last-vector-k255,find-first-vector-k16,find-first-vector-k64,find-first-vector-k255'
Invoke-TextScanBatch punct '8' '64,256,1024' 'search-first-vector-k8-u123,search-first-vector-k32-u123,search-first-vector-k128-u123,find-first-vector-k128-u123'
./tools/scale-suite/run.ps1 -TextScan -Shapes 'search-last-cells-k16-u123,search-last-vector-k16-u123,search-last-map-k16-u123,search-last-once-k16-u123,search-skip-vector-k16-u123,search-vary-vector-k16-u123,find-last-vector-k16-u123' -Readers '4,16,64' -Inputs '512' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/textscan-four
```
