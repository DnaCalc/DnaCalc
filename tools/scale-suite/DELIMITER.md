# Extracting a field next to a delimiter

[Generator](delimited.ps1) · [Parameters](README.md#extracting-delimited-fields) · [Medians and ranges](delimiter-92c2d5a0f.csv)

## The rest of the record matters even after the first match

C1 starts with the current digit in A1, then a colon and 32,765 copies
of x. B1 asks TEXTBEFORE for the digit 512 times. Each request needs
only the first two characters. In a single spill, supplying the whole
record or just its first two characters took **98.81 and 2.95 ms**
respectively in DNA. Excel took **1.63 and 2.08 ms**.
Both workbooks rebuild the complete C1 string on every edit.

```excel
=SEQUENCE(512)+--TEXTBEFORE($C$1,":",1+0*SEQUENCE(512))
=SEQUENCE(512)+--TEXTBEFORE(LEFT($C$1,2),":",1+0*SEQUENCE(512))
```

The 512 instance numbers are all 1. The control still requests 512
extractions. Another control (`once`) extracts once and adds the digit
to SEQUENCE. Reversing the location of the padding and requesting
instance −1 with TEXTAFTER gives 84.44 and 3.48 ms in DNA.

Times are medians of three trials in milliseconds. Repeat is the last
write in A1 = 1 → 2 → 1 → 2. DNA uses one worker except in the column
marked (4). N counts results. M is the number of extra characters on
the far side of the delimiter. The CSV has the first calculation, open,
edit cycle, dispatch, timing ranges and memory where available.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `before-edge-vector-d1` | 512 | 32765 | 120.87 | 1.67 | 98.81 | 90.56 | 1.63 |
| `before-cut-vector-d1` | 512 | 32765 | 2.91 | 1.34 | 2.95 | 2.72 | 2.08 |
| `before-edge-once-d1` | 512 | 32765 | 1.49 | 1.35 | 1.38 | 1.24 | 1.18 |
| `after-edge-vector-d1` | 512 | 32765 | 98.62 | 1.59 | 84.44 | 79.24 | 1.56 |
| `after-cut-vector-d1` | 512 | 32765 | 3.21 | 1.50 | 3.48 | 2.63 | 1.56 |
| `before-flip-vector-d1` | 512 | 32765 | 2.75 | 1.40 | 89.44 | 107.65 | 1.52 |
| `after-flip-vector-d1` | 512 | 32765 | 2.74 | 1.64 | 78.25 | – | 1.86 |

* In the same `before-flip` workbook, IF supplies the short input at
  A1 = 1 and the long one at 2. DNA took 101.68 ms on edit,
  2.47 ms on restore and 89.44 ms on repeat.
  Dispatch on repeat took 0.08 ms.
* Without a vector, 512 separate calls to TEXTBEFORE with the default
  instance took 81.12 ms. The equivalent LEFT with FIND took
  6.96 ms. This comparison uses the very same source and
  a separate formula per result in both cases.

## Independent changes to result count and record length

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `before-edge-vector-d1` | 32 | 32 | 0.39 | 0.99 | 0.29 | – | 0.99 |
| `before-edge-vector-d1` | 32 | 2048 | 0.89 | 0.90 | 1.09 | – | 0.99 |
| `before-edge-vector-d1` | 32 | 32765 | 8.34 | 1.08 | 7.71 | – | 1.08 |
| `before-edge-vector-d1` | 128 | 32 | 0.87 | 1.19 | 0.75 | – | 1.19 |
| `before-edge-vector-d1` | 128 | 2048 | 2.30 | 1.25 | 2.09 | – | 1.23 |
| `before-edge-vector-d1` | 128 | 32765 | 33.34 | 1.09 | 33.09 | – | 1.15 |
| `before-edge-vector-d1` | 512 | 32 | 2.55 | 2.24 | 2.58 | – | 1.79 |
| `before-edge-vector-d1` | 512 | 2048 | 8.65 | 1.44 | 7.62 | – | 1.40 |
| `before-edge-vector-d1` | 2048 | 8190 | 88.55 | 2.43 | 88.92 | – | 2.68 |
| `before-cut-vector-d1` | 2048 | 8190 | 9.24 | 2.56 | 8.84 | – | 2.36 |
| `before-edge-cells-d1` | 2048 | 8190 | 103.06 | 1.49 | 96.86 | – | 1.44 |

The long-record cases show a cost that grows with both N and M. The
`forms` batch compares cells, a single spill, a MAP callback and a
single extraction. In `vary`, two colons sit beside the digit and the
requested occurrence alternates between the nearer and farther colon.
Only the outer digit is kept. This makes the requests different while
keeping every answer within the first or last three characters.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `before-edge-cells-d1` | 512 | 32765 | 99.17 | 1.32 | 77.14 | 79.63 | 1.59 |
| `before-edge-map-d1` | 512 | 32765 | 104.95 | 1.73 | 92.56 | 86.06 | 1.90 |
| `before-plain-cells-d1` | 512 | 32765 | 84.75 | 1.33 | 81.12 | 79.95 | 1.65 |
| `before-locate-cells-d1` | 512 | 32765 | 15.22 | 1.14 | 6.96 | 7.58 | 1.26 |
| `after-edge-cells-d1` | 512 | 32765 | 88.39 | 1.10 | 76.34 | 78.91 | 1.74 |
| `after-edge-map-d1` | 512 | 32765 | 120.66 | 1.57 | 73.70 | 89.80 | 1.98 |
| `before-vary-vector-d1` | 512 | 32764 | 116.45 | 1.66 | 87.34 | – | 1.89 |
| `before-vary-map-d1` | 512 | 32764 | 115.63 | 1.96 | 93.23 | – | 2.25 |
| `after-vary-vector-d1` | 512 | 32764 | 90.98 | 1.88 | 73.46 | – | 1.75 |

## More delimiters, more matches and case folding

N and M stay fixed in each comparison. The `dict` batch adds delimiters
that never occur, from z1 through z63. The colon comes first unless
the name ends in `last`. The `flags` batch replaces every x with a colon
(`dense`) or asks for case-insensitive matching (`fold`). The digit to
extract is unchanged throughout.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `before-edge-vector-d1` | 64 | 4094 | 1.70 | 0.99 | 1.58 | 1.66 | 1.21 |
| `before-edge-vector-d2` | 64 | 4094 | 3.08 | 1.16 | 3.30 | – | 1.17 |
| `before-edge-vector-d8` | 64 | 4094 | 9.80 | 1.24 | 9.20 | – | 1.13 |
| `before-edge-vector-d32` | 64 | 4094 | 36.38 | 1.12 | 34.84 | – | 1.11 |
| `before-edge-vector-d64` | 64 | 4094 | 77.33 | 1.27 | 73.30 | 68.88 | 1.17 |
| `before-edge-vector-d64-last` | 64 | 4094 | 72.97 | 1.34 | 67.21 | 80.82 | 1.37 |
| `before-cut-vector-d64` | 64 | 4094 | 1.33 | 1.78 | 1.41 | 1.34 | 1.49 |
| `before-edge-once-d64` | 64 | 4094 | 1.42 | 1.17 | 1.34 | – | 1.05 |
| `before-edge-vector-d1` | 128 | 32764 | 28.94 | 1.35 | 28.56 | – | 1.11 |
| `before-fold-vector-d1` | 128 | 32764 | 97.70 | 7.76 | 95.04 | – | 8.24 |
| `before-dense-vector-d1` | 128 | 32764 | 53.64 | 1.30 | 55.86 | – | 1.21 |
| `after-edge-vector-d1` | 128 | 32764 | 27.92 | 1.17 | 27.12 | – | 1.41 |
| `after-fold-vector-d1` | 128 | 32764 | 100.17 | 8.64 | 100.53 | – | 8.59 |
| `after-dense-vector-d1` | 128 | 32764 | 49.62 | 1.06 | 61.53 | – | 1.61 |

Expanding the list from one delimiter to 64 multiplied the DNA repeat
time by 46.5×. Excel took 1.21 and 1.17 ms respectively.
Giving the same long list only the two relevant characters brought
the DNA repeat time back to 1.41 ms. The `alts` batch repeats
these controls for shorter records.

## Reading a different field at every position

The `series` cases parse N distinct four-digit fields, with one colon
per field and M unused characters beyond them. The source contains
0002 through 0513 when N = 512 and A1 = 1, then 0003 through 0514
when A1 becomes 2. The first pair of formulas below reads the fields
before the padding. The second pair reads them after the padding.

```excel
=--RIGHT(TEXTBEFORE($C$1,":",SEQUENCE(512)),4)
=--TAKE(TEXTSPLIT($C$1,,":"),512)
=--LEFT(TEXTAFTER($C$1,":",SEQUENCE(512)-513),4)
=--TAKE(TEXTSPLIT($C$1,,":"),-512)
```

The repeated approach creates prefixes or suffixes with different
lengths, so copying those strings also costs time. The earlier
single-digit experiment separates that effect from scanning past a
match. The `offset` control uses MID with known field widths.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `before-series-vector-d1` | 512 | 30207 | 98.55 | 5.80 | 88.70 | 83.31 | 4.94 |
| `before-series-map-d1` | 512 | 30207 | 118.12 | 5.22 | 96.48 | – | 5.33 |
| `before-series-cells-d1` | 512 | 30207 | 99.95 | 1.74 | 81.41 | 82.80 | 1.62 |
| `before-fields-vector-d1` | 512 | 30207 | 1.23 | 1.60 | 1.29 | 1.06 | 1.73 |
| `before-offset-vector-d1` | 512 | 30207 | 29.35 | 1.27 | 8.66 | – | 1.51 |
| `after-series-vector-d1` | 512 | 30207 | 89.26 | 5.17 | 76.26 | 72.02 | 5.41 |
| `after-fields-vector-d1` | 512 | 30207 | 1.34 | 1.69 | 1.46 | 1.31 | 1.66 |
| `after-offset-vector-d1` | 512 | 30207 | 28.81 | 1.29 | 9.35 | – | 1.67 |

With just **one** unused character, increasing N from 512 to 1,536
tripled the number of fields and approximately tripled the source
length. Repeat time in DNA grew 7.2× for successive TEXTBEFORE requests
and 2.6× for a single TEXTSPLIT. The `series` batch varies N and M
independently and `many` repeats the comparison with eight delimiters.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `before-series-vector-d1` | 512 | 1 | 13.87 | 7.15 | 14.22 | – | 5.82 |
| `before-fields-vector-d1` | 512 | 1 | 1.09 | 1.30 | 1.02 | – | 1.44 |
| `after-series-vector-d1` | 512 | 1 | 10.10 | 5.68 | 11.22 | – | 5.60 |
| `after-fields-vector-d1` | 512 | 1 | 1.05 | 1.34 | 1.06 | – | 1.38 |
| `before-series-vector-d1` | 1536 | 1 | 103.84 | 36.68 | 102.31 | 100.90 | 33.95 |
| `before-fields-vector-d1` | 1536 | 1 | 2.76 | 1.59 | 2.68 | 2.62 | 2.00 |
| `after-series-vector-d1` | 1536 | 1 | 79.45 | 42.27 | 74.34 | 72.31 | 36.76 |
| `after-fields-vector-d1` | 1536 | 1 | 2.59 | 1.96 | 2.42 | 2.60 | 2.01 |
| `before-series-vector-d8` | 128 | 15744 | 77.93 | 1.84 | 75.86 | – | 2.61 |
| `before-fields-vector-d8` | 128 | 15744 | 0.98 | 1.78 | 0.96 | – | 1.95 |

At 512 fields with 30,207 trailing characters, the array of distinct
TEXTBEFORE requests took 88.70 ms against 1.29 ms for TEXTSPLIT in DNA.
Excel took 4.94 and 1.73 ms. The separate-cell variant took 81.41 ms in DNA
and 1.62 ms in Excel. Worker settings especially matter for independent
formulas. The four-worker DNA replay took 82.80 ms.

## Source of the extra work

For these nonempty delimiters, [the text kernel](../../crates/calc-func/src/ported/text_more.rs#L118)
prepares the input, walks it in the requested direction, collects
boundaries and [selects the requested one](../../crates/calc-func/src/ported/text_more.rs#L151)
after the loop. At each position [longest_at](../../crates/calc-func/src/ported/text_more.rs#L68)
checks the delimiter alternatives. A digit followed immediately by a
colon still leaves almost the whole input to visit. The additional
matches in `dense` contribute more boundaries. [TEXTSPLIT](../../crates/calc-func/src/ported/text_more.rs#L170)
can build all fields in one pass.

These timings are consistent with repeated work proportional to the
product of requests, record length and delimiter count for short
delimiters. They do not establish an asymptotic bound. Compare within
each engine first because system load varied and the Excel timings
include COM.


## Verification and reproduction

The 570 paired trials covered 190 batch settings and
190 distinct shape and size combinations. Four-worker replays added
78 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. DNA checked the saved values on reopening and after
recalculation. Excel checked the next cell was blank. All five DNA publication
counts matched N + 1 for cells and 2 for spills. No navigation was timed. The 276 existing SEARCH and FIND settings in [the earlier sweep](TEXTSCAN.md) generated identical workbook parts before and after this extension.

* Windows checkout `92c2d5a0f` used the optimized native perf build
  from `02175f352`.
  Calculation and benchmark sources matched. Changes to add-ins, desktop and site content and the host proposal report were outside the measured paths.
  SHA-256 `83C8533657DBD8A441695B1CFA3CA30FC2BBC0EBC9986437D499EB8F508B1A48`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 23.8 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-DelimiterBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -TextScan -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/delimiter-$Id"
}
Invoke-DelimiterBatch grid '32,128,512' '32,2048,32765' 'before-edge-vector-d1,before-cut-vector-d1,before-edge-once-d1,after-edge-vector-d1,after-cut-vector-d1' 1
Invoke-DelimiterBatch forms '512' '32765' 'before-edge-cells-d1,before-edge-map-d1,before-plain-cells-d1,before-locate-cells-d1,before-direct-vector-d1,before-plain-map-d1,before-flip-vector-d1,after-edge-cells-d1,after-edge-map-d1,after-edge-once-d1,after-direct-vector-d1,after-flip-vector-d1' 1
Invoke-DelimiterBatch count '64,2048' '8190' 'before-edge-vector-d1,before-cut-vector-d1,before-edge-cells-d1,before-plain-cells-d1,before-flip-cells-d1,after-edge-vector-d1,after-edge-cells-d1' 1
Invoke-DelimiterBatch vary '512' '256,32764' 'before-vary-vector-d1,before-vary-map-d1,after-vary-vector-d1,after-vary-map-d1,before-dense-vector-d1,after-dense-vector-d1,before-fold-vector-d1,after-fold-vector-d1' 1
Invoke-DelimiterBatch dict '64' '4094' 'before-edge-vector-d1,before-edge-vector-d2,before-edge-vector-d8,before-edge-vector-d32,before-edge-vector-d64,before-edge-vector-d64-last,before-cut-vector-d64,before-edge-once-d64,after-edge-vector-d64,after-edge-vector-d64-last,after-cut-vector-d64' 1
Invoke-DelimiterBatch series '32,256,1024' '1,8192' 'before-series-vector-d1,before-fields-vector-d1,after-series-vector-d1,after-fields-vector-d1,before-offset-vector-d1' 1
Invoke-DelimiterBatch list '512' '30207' 'before-series-vector-d1,before-series-map-d1,before-series-cells-d1,before-fields-vector-d1,before-offset-vector-d1,after-series-vector-d1,after-series-map-d1,after-series-cells-d1,after-fields-vector-d1,after-offset-vector-d1' 1
Invoke-DelimiterBatch many '128' '64,15744' 'before-series-vector-d8,before-fields-vector-d8,after-series-vector-d8,after-fields-vector-d8' 1
Invoke-DelimiterBatch scale '64,128,512,1536' '1' 'before-series-vector-d1,before-fields-vector-d1,after-series-vector-d1,after-fields-vector-d1' 1
Invoke-DelimiterBatch flags '128' '512,8192,32764' 'before-edge-vector-d1,before-fold-vector-d1,before-dense-vector-d1,after-edge-vector-d1,after-fold-vector-d1,after-dense-vector-d1' 1
Invoke-DelimiterBatch alts '64' '62,1022' 'before-edge-vector-d64,before-edge-vector-d64-last,before-cut-vector-d64,after-edge-vector-d64,after-cut-vector-d64' 1
Invoke-DelimiterBatch grid4 '512' '32765' 'before-edge-vector-d1,before-cut-vector-d1,before-edge-once-d1,after-edge-vector-d1,after-cut-vector-d1' 4
Invoke-DelimiterBatch forms4 '512' '32765' 'before-edge-cells-d1,before-edge-map-d1,before-plain-cells-d1,before-locate-cells-d1,before-flip-vector-d1,after-edge-cells-d1,after-edge-map-d1' 4
Invoke-DelimiterBatch list4 '512' '30207' 'before-series-vector-d1,before-series-cells-d1,before-fields-vector-d1,after-series-vector-d1,after-fields-vector-d1' 4
Invoke-DelimiterBatch dict4 '64' '4094' 'before-edge-vector-d1,before-edge-vector-d64,before-edge-vector-d64-last,before-cut-vector-d64,after-edge-vector-d64' 4
Invoke-DelimiterBatch scale4 '1536' '1' 'before-series-vector-d1,before-fields-vector-d1,after-series-vector-d1,after-fields-vector-d1' 4
```
