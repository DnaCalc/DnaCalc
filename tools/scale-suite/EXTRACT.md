# Reading one character from a shared string

[Generator](extract.ps1) · [Parameters](README.md#extracting-characters-from-shared-text) · [All measurements](extract-fc47beb6d.csv)

**RIGHT slows down as unrelated text is added to the left.** Reading
one or two ASCII letters from the end of a string 256 times in one
spill took DNA 1.23 ms at 32 characters and 31.94 ms at 32,767.
Excel took 1.61 and 1.39 ms. The single-lookup control returns the
same 256 numbers in 0.50 ms on DNA at the largest size.

There is a second cost even when the formula only reads the first
letter or asks for the stored length. A third set of controls separates
the cost of walking to a position under compatibility version 2, which
is also visible in Excel.

N counts results. M counts UTF-16 units in the single input cell C1.
A1 changes from 1 to 2, back to 1 and again to 2. Repeat is that last
edit. Tables show medians of three runs in **milliseconds**. DNA used
one worker unless indicated. Excel reported 16 threads. Compare changes
within each engine, especially when times are close to the COM overhead.

## RIGHT and the length of the unused prefix

The text begins with AB and ends with BA. Each row must read A when
A1 is 1 and B when it is 2. In `vector` the function receives N counts
from `A1+0*SEQUENCE(N)`. In `once` only the final addition uses SEQUENCE.
The `left` control takes A1 characters from the start and uses RIGHT
on just those one or two letters. This keeps the results identical.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `right-vector-v2` | 256 | 32 | 1.95 | 1.20 | 1.13 | 1.23 | 1.61 |
| `right-vector-v2` | 256 | 512 | 2.61 | 1.46 | 0.93 | 1.32 | 1.30 |
| `right-vector-v2` | 256 | 4096 | 3.83 | 3.11 | 1.62 | 3.10 | 1.24 |
| `right-vector-v2` | 256 | 32767 | 31.65 | 33.28 | 1.24 | 31.94 | 1.39 |
| `head-vector-v2` | 256 | 32767 | 16.16 | 16.91 | 5.71 | 16.73 | 5.71 |
| `tail-vector-v2` | 256 | 32767 | 28.48 | 29.29 | 16.46 | 22.50 | 15.36 |
| `tail-vector-v1` | 256 | 32767 | 17.95 | 16.62 | 1.35 | 6.87 | 1.39 |
| `left-vector-v2` | 256 | 32767 | 18.18 | 17.77 | 1.09 | 8.36 | 1.44 |
| `right-vector-v1` | 256 | 32767 | 31.89 | 29.47 | 1.09 | 27.76 | 1.39 |
| `tail-once-v2` | 256 | 32767 | 1.18 | 0.53 | 1.18 | 0.51 | 1.19 |
| `right-once-v2` | 256 | 32767 | 1.20 | 0.60 | 1.02 | 0.50 | 1.25 |

Both workbook versions show the RIGHT penalty. At M = 32,767 all
three DNA version 2 repeats took 29–45 ms. The median dispatch was
0.09 ms and a full calculation took 33.28 ms. Even the first-letter
MID control slows, though it never needs a position beyond 2.

### Independent formulas and changes to the source

At fixed M = 16,384 the `cells` formulas each call RIGHT. In the MAP
spill one formula makes all the calls. Four requested DNA workers at
N = 1,024 reduce separate formulas from 34.16 to 12.57 ms. The MAP
spill takes 33.87 ms with four versus 32.74 with one. In `live`, A1
changes the source text itself and the result formulas read only C1. RIGHT inside MAP takes 11.99 ms
in DNA versus 1.49 in Excel even with this different dependency.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `right-cells-v2` | 16 | 16384 | 1.58 | 1.20 | 0.83 | 1.07 | 1.02 |
| `right-cells-v2` | 128 | 16384 | 8.56 | 6.97 | 0.99 | 6.51 | 1.22 |
| `right-cells-v2` | 1024 | 16384 | 35.44 | 34.05 | 1.23 | 34.16 | 1.58 |
| `tail-cells-v2` | 1024 | 16384 | 32.14 | 31.12 | 4.11 | 30.06 | 4.75 |
| `tail-cells-v1` | 1024 | 16384 | 9.87 | 8.70 | 1.45 | 9.36 | 1.30 |
| `head-cells-v2` | 1024 | 16384 | 9.42 | 8.27 | 2.41 | 8.70 | 2.57 |
| `right-map-v2` | 1024 | 16384 | 49.49 | 51.14 | 6.55 | 32.74 | 5.82 |
| `tail-vector-v2` | 1024 | 16384 | 40.72 | 33.61 | 29.73 | 24.85 | 28.69 |
| `left-map-v2-live` | 256 | 16384 | 4.49 | 9.12 | 1.36 | 4.75 | 1.82 |
| `right-map-v2-live` | 256 | 16384 | 15.25 | 13.13 | 1.42 | 11.99 | 1.49 |
| `right-once-v2-live` | 256 | 16384 | 1.42 | 0.59 | 1.05 | 0.55 | 1.29 |

## Length and first-letter reads

Version 1 LEN can use the stored unit count. In `len-map-v1`, the
length should be M throughout. Each element subtracts M and adds its
index and A1. The same string is used by all elements. Changing only
M raises repeat from 1.08 ms at 4,096 units to 16.91 ms at 32,767.
Excel increases from 1.52 to 3.40 ms.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `head-map-v2` | 256 | 4096 | 1.98 | 1.28 | 2.11 | 1.18 | 2.26 |
| `len-map-v1` | 256 | 4096 | 1.79 | 1.11 | 1.32 | 1.08 | 1.52 |
| `head-map-v2` | 256 | 12288 | 3.39 | 2.15 | 4.88 | 1.41 | 3.93 |
| `len-map-v1` | 256 | 12288 | 4.82 | 2.67 | 1.95 | 1.33 | 2.20 |
| `head-map-v2` | 256 | 12800 | 5.81 | 7.58 | 6.05 | 4.29 | 3.96 |
| `len-map-v1` | 256 | 12800 | 5.18 | 7.48 | 2.03 | 3.19 | 2.77 |
| `head-map-v2` | 256 | 16384 | 5.90 | 9.44 | 5.15 | 4.27 | 4.55 |
| `len-map-v1` | 256 | 16384 | 5.62 | 3.34 | 2.24 | 4.11 | 2.46 |
| `head-map-v2` | 256 | 32767 | 16.58 | 16.30 | 8.76 | 16.19 | 8.15 |
| `len-map-v1` | 256 | 32767 | 18.05 | 17.68 | 3.20 | 16.91 | 3.40 |
| `head-once-v2` | 256 | 32767 | 1.09 | 0.51 | 0.99 | 0.46 | 1.07 |

The finer sweep finds a rise around 12–14 thousand units for MAP.
The exact onset varies by formula and phase. The `boundary`, `edge`,
`transition` and `knee` batches include neighboring sizes. There is
no consistent jump unique to 32,767. The ten version 1 LEN medians from
32,512 through 32,767 units stay between 15 and 17 ms.

## MID and compatibility version

The `position` batch reads one letter from alternating AB at a fixed
percentage of the string, plus A1. Each pair at the same position
differs only by the workbook version extension. At 16,384 units,
moving from the first to the last pair raises DNA repeat from 2.81 to 13.00 ms
under version 2, compared with 3.09 to 3.15 ms under version 1.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `at0-vector-v2` | 512 | 16384 | 9.82 | 2.92 | 7.07 | 2.81 | 6.45 |
| `at25-vector-v2` | 512 | 16384 | 18.91 | 5.40 | 8.53 | 5.59 | 8.08 |
| `at50-vector-v2` | 512 | 16384 | 10.45 | 13.89 | 11.45 | 7.80 | 10.50 |
| `at75-vector-v2` | 512 | 16384 | 15.65 | 15.56 | 12.58 | 12.90 | 12.25 |
| `at100-vector-v2` | 512 | 16384 | 20.91 | 18.89 | 13.83 | 13.00 | 14.40 |
| `at0-vector-v1` | 512 | 16384 | 16.84 | 11.59 | 1.14 | 3.09 | 1.47 |
| `at100-vector-v1` | 512 | 16384 | 11.45 | 7.36 | 1.16 | 3.15 | 1.34 |

For `walk` and `back`, each row reads a different position until the
offset wraps. Both compensate for alternating A and B. With 1,024 rows
on 32,767 units, the forward walk stays near the start. The backward
walk stays near the end. DNA takes 17.87 versus 57.81 ms for the
two spills. The separate formulas show the same direction. With only
1,025 units, both walks visit the same positions in different orders.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `walk-vector-v2` | 1024 | 1025 | 9.80 | 8.73 | 2.96 | 8.33 | 3.33 |
| `back-vector-v2` | 1024 | 1025 | 10.54 | 9.65 | 3.74 | 9.35 | 3.36 |
| `walk-cells-v2` | 1024 | 32767 | 17.22 | 15.34 | 3.47 | 15.56 | 3.72 |
| `walk-vector-v2` | 1024 | 32767 | 65.62 | 25.67 | 22.72 | 17.87 | 19.85 |
| `back-vector-v2` | 1024 | 32767 | 107.11 | 64.18 | 45.31 | 57.81 | 54.62 |
| `back-cells-v2` | 1024 | 32767 | 58.79 | 57.58 | 7.56 | 66.13 | 7.72 |

In the separate `walk` grid, with 4,096 results and 4,096 units, a
forward walk takes 45.58 ms versus 35.41 ms under version 1. The
position effect is easiest to see with a long string and relatively
few requests at the far end. Excel with compatibility version 2 also takes longer at later positions,
so the extra work on RIGHT and version 1 LEN is a clearer difference.

## Empty results and Unicode

* `short` asks RIGHT for A1 minus one characters. Even when A1 is
  restored to 1 and **every call returns empty text**, 128 requests
  over 32,767 units take 17.00 ms in DNA and 1.11 in Excel under
  version 2. On repeat, every call returns one letter.
* `empty` asks MID for zero characters near the end. `past` starts
  beyond the end. Both require a zero length. Version 2 still costs
  more than version 1 in both engines.
* In the `letters` batch, vary the contents between AB and BA without
  changing the UTF-16 unit count. The tail index accounts for the
  workbook's treatment of surrogate pairs. The `bytes` batch keeps
  the inputs ASCII for MIDB, RIGHTB and LENB.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `empty-vector-v1` | 128 | 32767 | 8.93 | 8.34 | 1.09 | 8.55 | 1.30 |
| `empty-vector-v2` | 128 | 32767 | 12.60 | 11.49 | 7.08 | 11.03 | 7.44 |
| `past-vector-v1` | 128 | 32767 | 9.25 | 9.15 | 0.97 | 8.07 | 1.38 |
| `past-vector-v2` | 128 | 32767 | 11.40 | 11.67 | 7.62 | 11.55 | 8.25 |
| `short-vector-v2` | 128 | 32767 | 15.53 | 15.81 | 0.93 | 15.61 | 1.37 |
| `tail-vector-v1-pair` | 256 | 16384 | 6.59 | 5.18 | 1.13 | 1.48 | 1.20 |
| `tail-vector-v2` | 256 | 16384 | 13.24 | 9.99 | 8.35 | 7.75 | 7.15 |
| `tail-vector-v2-single` | 256 | 16384 | 13.83 | 8.79 | 9.52 | 9.96 | 7.46 |
| `tail-vector-v2-wide` | 256 | 16384 | 11.17 | 9.79 | 7.32 | 8.84 | 7.46 |
| `tail-vector-v2-pair` | 256 | 16384 | 18.05 | 16.72 | 9.82 | 15.57 | 10.49 |

## Larger formula sets

At 8,192 results, lengthening the input from 32 to 4,096 units
increases DNA repeat for the RIGHT spill from 30.77 to 83.66 ms.
Evaluating RIGHT just once takes 6.95 and 7.08 ms. Excel takes 6.06 ms for
the repeated call at M = 4,096. The two long-input DNA spills have similar median process peaks (15.3 and 14.9 MiB).
Peak memory does not tell us how many temporary copies were made.

| Case | N | M | DNA first | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `head-cells-v2` | 8192 | 4096 | 60.75 | 49.62 | 4.04 | 52.62 | 4.83 |
| `tail-cells-v2` | 8192 | 4096 | 109.02 | 98.59 | 7.91 | 101.56 | 8.35 |
| `tail-map-v2` | 8192 | 4096 | 80.16 | 78.91 | 64.51 | 78.74 | 65.48 |
| `tail-vector-v2` | 8192 | 4096 | 81.68 | 75.43 | 59.99 | 76.50 | 56.87 |
| `tail-once-v2` | 8192 | 4096 | 7.54 | 7.18 | 1.92 | 7.07 | 2.32 |
| `right-vector-v2` | 8192 | 4096 | 80.77 | 82.65 | 5.39 | 83.66 | 6.06 |
| `right-once-v2` | 8192 | 4096 | 7.71 | 7.13 | 1.82 | 7.08 | 1.81 |

## Source pointers

* [Text coercion](../../crates/calc-func/src/coerce.rs#L275) can borrow
  existing text. The [argument helper](../../crates/calc-func/src/catalogue/kit.rs#L358)
  calls `into_owned()` and [constructs an ExcelText](../../crates/calc-value/src/value.rs#L103).
  This is a candidate for work proportional to input length even for
  version 1 LEN or a single character at the start.
* [Workbook version on import](../../crates/calc-doc/src/load/mod.rs#L1775)
  and [version on new workbooks](../../crates/calc-doc/src/blank.rs#L37).
  [MID](../../crates/calc-func/src/catalogue/text_functions.rs#L160)
  selects the character policy before taking the slice.
* [Finding a character boundary](../../crates/calc-func/src/ported/text_kernels.rs#L82)
  walks forward. [MID](../../crates/calc-func/src/ported/text_kernels.rs#L142)
  in version 2 finds the start and end from the beginning. It finds
  the start before checking for a zero count.
* [RIGHT](../../crates/calc-func/src/ported/text_kernels.rs#L133)
  counts the decoded characters and walks from the front to the
  start of the suffix. LEFT only needs the requested prefix.
  [LEN](../../crates/calc-func/src/catalogue/text_functions.rs#L529)
  also distinguishes the two versions.

These paths are leads for profiling. Timings describe this range of
inputs and do not establish exact complexity bounds.

## Verification and reproduction

All 1395 pairs across 465 batch settings (458 distinct shape and
size combinations) passed. An additional 108 DNA trials used four
requested workers. Every generated workbook matched its original hash
after regeneration. Both engines checked each B result against row plus
A1 after every calculation, edit, restore and repeat. Excel also checked
the workbook version and the first blank below the outputs. DNA checked
publication counts, saved caches and recalculation after reopening.
Navigation was outside this experiment.

* Windows native perf build at `fc47beb6d`. Executable SHA-256
  `BFEDA062E98292D2E21FF1F87956E9422709EE0D442EA493DB30B1729D96B922`.
  Each DNA trial ran in a new process. Import precedes first calculation.
  Edits include dispatch, calculation and publication.
* Private Excel 16.0 build 20729 reported 16 calculation threads. Open
  may include calculation. A warm-up CalculateFull precedes the timed
  full calculation. Excel timings include COM. Checks and workbook
  creation are outside the calculation intervals.
* The CSV reports microseconds and bytes. DNA process peak private
  memory reached 25.4 MiB including checks and save. Excel memory
  was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
Choose any batch after defining the function. These commands start a
guarded Excel session per paired batch. The capture used one guarded
session for all paired workbooks.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-ExtractBatch($Id,$N,$M,$Shapes){
    ./tools/scale-suite/run.ps1 -Extract -Shapes $Shapes -Readers $N -Inputs $M `
        -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/extract-$Id"
}
Invoke-ExtractBatch width '256' '32,512,4096,32767' 'head-vector-v2,tail-vector-v2,tail-vector-v1,left-vector-v2,right-vector-v2,right-vector-v1,tail-once-v2,right-once-v2'
Invoke-ExtractBatch readers '16,128,1024' '256,16384' 'tail-cells-v2,tail-cells-v1,right-cells-v2,head-cells-v2,right-map-v2,tail-vector-v2'
Invoke-ExtractBatch offset '256' '1024,32766' 'at0-vector-v2,at1-vector-v2,at10-vector-v2,at25-vector-v2,at50-vector-v2,at75-vector-v2,at100-vector-v2,at100-vector-v1'
Invoke-ExtractBatch bytes '256' '64,2048,32767' 'tail-map-v1,tail-map-v2,midb-map-v2,right-map-v1,right-map-v2,rightb-map-v2,len-map-v1,len-map-v2,lenb-map-v2'
Invoke-ExtractBatch empty '128' '64,2048,32767' 'empty-vector-v1,empty-vector-v2,past-vector-v1,past-vector-v2,short-vector-v1,short-vector-v2,head-vector-v2,tail-vector-v2'
Invoke-ExtractBatch live '256' '64,1024,16384' 'left-map-v2-live,right-map-v2-live,head-map-v2-live,tail-map-v2-live,tail-map-v1-live,tail-cells-v2-live,tail-once-v2-live,right-once-v2-live'
Invoke-ExtractBatch letters '256' '512,16384' 'tail-vector-v1-pair,tail-vector-v2,tail-vector-v2-single,tail-vector-v2-wide,tail-vector-v2-pair,right-vector-v2,right-vector-v2-pair,len-map-v1-pair,len-map-v2-single,len-map-v2-pair'
Invoke-ExtractBatch walk '64,512,4096' '64,512,4096' 'walk-vector-v1,walk-vector-v2,back-vector-v2,back-vector-v1'
Invoke-ExtractBatch ladder '1024' '1025,8193,32767' 'walk-map-v2,walk-cells-v2,walk-vector-v2,walk-vector-v1,back-vector-v2,back-cells-v2'
Invoke-ExtractBatch diagonal '128' '128' 'walk-vector-v1,walk-vector-v2,back-vector-v2,walk-map-v2'
Invoke-ExtractBatch lengths '512' '64,2048,16384' 'len-cells-v1,len-cells-v2,len-map-v2,len-once-v2,tail-once-v2,tail-map-v2,tail-vector-v2,tail-cells-v2'
Invoke-ExtractBatch ends '512' '128,8192,32767' 'left-map-v2,right-map-v2,short-map-v2,head-map-v2,tail-map-v2,empty-map-v2,past-map-v2'
Invoke-ExtractBatch large '8192' '32,4096' 'head-cells-v2,tail-cells-v2,tail-map-v2,tail-vector-v2,tail-once-v2,right-vector-v2,right-once-v2'
Invoke-ExtractBatch boundary '128' '8192,16384,24576,30000,32000,32765,32766,32767' 'head-vector-v2,head-vector-v1,head-map-v2,head-cells-v2,left-vector-v2'
Invoke-ExtractBatch edge '256' '32512,32704,32736,32752,32758,32759,32760,32761,32764,32767' 'head-vector-v2,head-map-v2,len-map-v1,head-once-v2'
Invoke-ExtractBatch position '512' '4096,16384' 'at0-vector-v2,at25-vector-v2,at50-vector-v2,at75-vector-v2,at100-vector-v2,at0-vector-v1,at100-vector-v1'
Invoke-ExtractBatch transition '256' '4096,8000,8176,8191,8192,8193,8208,9000,10240,12288,14336,16384' 'head-vector-v2,head-map-v2,len-map-v1,head-once-v2'
Invoke-ExtractBatch knee '256' '12289,12544,12800,13056,13312,13568,13824,14080,14335' 'head-map-v2,len-map-v1,head-vector-v1'
./tools/scale-suite/run.ps1 -Extract -Shapes 'tail-cells-v2,tail-cells-v1,right-cells-v2,head-cells-v2,right-map-v2,tail-vector-v2' -Readers '16,128,1024' -Inputs '256,16384' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/extract-four
```
