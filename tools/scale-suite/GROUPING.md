# GROUPBY and PIVOTBY depend on where a repeated key first appears

Swapping **two records** raised DNA full calculation from **27.72 to
271.50 ms** for GROUPBY on text keys. The same records, final sorted
outputs and 8,192 repeats were present in both cases. Excel took 61.20
and 54.44 ms. We could turn the slowdown on and off inside one workbook
by changing a filter.

A second cost appears with **just four keys** and the repeated key
first. Doubling the extra rows from 32,768 to 65,536 raised DNA
PIVOTBY time from 173 to 608 ms. Excel went from 19 to 35 ms. DNA
GROUPBY on the same inputs went from 28 to 60 ms.

[Generator](grouping.ps1) · [Shapes and limits](README.md#groupby-and-pivotby) · [All measurements](grouping-2940993ea.csv)

## One frequently repeated key

Introduce N distinct IDs, then repeat ID 1 another M times. The first
amount for ID 1 is 1 − M. Each repeat adds one. Every other ID has its
own number as its amount. Sorting the sums by the keys yields 1 through
N. Move the first record for ID 1 by swapping it with a later record
among the first N. For example, at N = 4 the first four IDs change
from 1, 2, 3, 4 to 4, 2, 3, 1. The tail is unchanged.

The main batch uses 1,024 keys and 8,192 repeats. All times are
milliseconds. First and last name the position of ID 1 in the input,
not the order of the results. Edit, restore and repeat write 2, 1 and
2 to A1 after starting at 1. All formulas add A1 to the final array.

| Shape | N | M | DNA full | Edit | Restore | Repeat | Excel full | Edit | Restore | Repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| sum-first | 1024 | 8192 | 17.62 | 22.52 | 19.38 | 20.38 | 26.15 | 30.20 | 29.97 | 30.29 |
| sum-last | 1024 | 8192 | 103.09 | 105.74 | 93.85 | 104.17 | 28.45 | 31.26 | 26.04 | 30.81 |
| sum-switch | 1024 | 8192 | 21.68 | 106.26 | 31.11 | 118.60 | 30.58 | 35.33 | 30.17 | 31.57 |
| text-first | 1024 | 8192 | 27.72 | 29.03 | 28.88 | 30.38 | 61.20 | 63.44 | 59.64 | 56.86 |
| text-last | 1024 | 8192 | 271.50 | 253.76 | 239.42 | 258.97 | 54.44 | 59.34 | 59.78 | 56.97 |
| text-switch | 1024 | 8192 | 33.83 | 240.34 | 31.74 | 233.91 | 51.79 | 52.72 | 51.95 | 49.78 |
| pivot-first | 1024 | 8192 | 31.05 | 32.92 | 30.21 | 33.76 | 27.14 | 26.65 | 27.24 | 27.51 |
| pivot-last | 1024 | 8192 | 106.31 | 118.27 | 109.06 | 115.25 | 32.29 | 34.56 | 32.69 | 34.96 |
| pivot-switch | 1024 | 8192 | 36.75 | 127.71 | 41.40 | 123.37 | 38.03 | 35.48 | 31.91 | 31.31 |

The switch cases include two candidate records for ID 1. The filter
admits the early record at 1 and the late record at 2. The late
record adds 10,000 to the first total, so reusing a stale result
would fail the exact check. The text case took 240.34 ms on the edit,
31.74 ms on restoration and 233.91 ms on repetition. The effect recurs
in the same session.

### Moving the first appearance in smaller steps

The position batch repeats the endpoints with the same dimensions and
adds positions 2, 256 and 512. Numbers are ordinary integer keys.
Text keys are `item00001` through `item01024`.

| Position | DNA numbers full | Repeat | Excel full | DNA text full | Repeat | Excel full |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| first | 20.17 | 16.79 | 31.62 | 25.03 | 23.92 | 60.09 |
| second | 16.88 | 24.10 | 31.58 | 28.14 | 31.37 | 58.56 |
| quarter | 36.77 | 37.58 | 26.44 | 80.79 | 84.59 | 60.82 |
| half | 56.62 | 93.71 | 34.17 | 158.09 | 186.82 | 55.74 |
| last | 105.70 | 101.48 | 27.83 | 256.63 | 301.46 | 59.40 |

### Varying the two dimensions separately

Numeric GROUPBY with SUM in the sweep batch. The contrast grows when
both dimensions are large and mostly disappears with no repeats.

| N | M | DNA full first | Last | DNA repeat first | Last | Excel full first | Last |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 0 | 0.53 | 0.67 | 0.50 | 0.70 | 2.09 | 1.07 |
| 64 | 512 | 1.18 | 1.25 | 1.37 | 1.40 | 1.74 | 1.46 |
| 64 | 4096 | 4.57 | 7.26 | 4.55 | 6.04 | 2.96 | 2.82 |
| 256 | 0 | 2.22 | 2.44 | 2.01 | 2.08 | 3.96 | 3.46 |
| 256 | 512 | 1.82 | 3.19 | 2.40 | 3.53 | 4.72 | 3.13 |
| 256 | 4096 | 5.73 | 14.55 | 5.51 | 15.29 | 4.92 | 4.23 |
| 1024 | 0 | 10.39 | 11.01 | 9.44 | 12.00 | 23.89 | 22.09 |
| 1024 | 512 | 9.86 | 16.38 | 9.53 | 17.39 | 27.65 | 27.25 |
| 1024 | 4096 | 11.05 | 56.36 | 12.45 | 61.56 | 27.26 | 21.87 |
| 2048 | 0 | 30.10 | 28.71 | 30.18 | 28.39 | 86.96 | 79.66 |
| 2048 | 512 | 31.10 | 38.96 | 29.93 | 38.73 | 99.98 | 82.96 |
| 2048 | 4096 | 34.79 | 118.36 | 30.65 | 120.84 | 95.60 | 76.69 |

With **no repeats**, many distinct keys are expensive in **both**
engines. DNA was faster on these grouping workloads at 4,096 keys.
The discrepancy above concerns the extra cost of late discovery when
one key is heavily repeated. The baseline batch measures full calculation
in ms. The pivot has one constant column key. Unique is SORT of UNIQUE.

| N | DNA numeric | Text | Pivot | Unique | Excel numeric | Text | Pivot | Unique |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 256 | 1.53 | 3.05 | 2.10 | 0.71 | 4.83 | 5.29 | 4.33 | 3.03 |
| 1024 | 11.98 | 17.96 | 11.05 | 3.32 | 28.21 | 54.99 | 31.40 | 2.75 |
| 2048 | 41.93 | 71.00 | 31.89 | 4.43 | 98.24 | 278.69 | 117.36 | 2.77 |
| 4096 | 145.95 | 249.00 | 118.03 | 7.67 | 395.07 | 877.51 | 391.60 | 3.77 |

### Other functions and fields

The controls batch uses 1,024 keys and 4,096 repeats. Full calculation
with MAX took 12.74 versus 53.40 ms in DNA. The effect also survived
turning the PIVOTBY keys into columns and transposing the result
(24.19 versus 72.55 ms). For comparison, sorting UNIQUE on the keys
alone took 4.88 versus 5.70 ms. That control omits aggregation.

With two GROUPBY fields, putting a constant **after** the key gave
14.52 versus 57.27 ms. Moving the constant **before** the key gave
23.28 versus 85.57 ms. In Excel both orders stayed between 25 and
33 ms on these full calculations.

[Group construction](https://github.com/DnaCalc/DnaCalc/blob/2940993ea66c521717a89453fc9b4c9bbf62fad6/crates/calc-func/src/catalogue/grouping.rs#L513)
looks through a list of groups in order of first appearance. Each new key
can require comparison with every earlier group. For N new keys followed
by M occurrences of a key in position p, this predicts
N × (N − 1) / 2 + M × p group comparisons, before sorting. A constant
first field makes even mismatches reach the next field.
[GROUPBY](https://github.com/DnaCalc/DnaCalc/blob/2940993ea66c521717a89453fc9b4c9bbf62fad6/crates/calc-func/src/catalogue/grouping.rs#L1061)
and [both PIVOTBY axes](https://github.com/DnaCalc/DnaCalc/blob/2940993ea66c521717a89453fc9b4c9bbf62fad6/crates/calc-func/src/catalogue/grouping.rs#L1419)
use this routine. These counts follow from the source. The suite times
the calls without instrumenting the engine.

## Many records and a fixed four-cell result

Put key 1 first, hold the number of keys at four and grow only the
repeated records. The long batch compares GROUPBY, PIVOTBY with keys
on rows, and PIVOTBY with keys on columns. Both pivots use one constant
field on the opposite axis. Totals are off. All three return the same
four numbers in B1:B4 after removing the labels. The table shows full
calculation in ms.

| Extra rows | DNA group | Pivot rows | Pivot columns | Excel group | Pivot rows | Pivot columns |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4096 | 5.18 | 10.86 | 8.39 | 2.79 | 3.70 | 3.44 |
| 16384 | 12.70 | 54.81 | 49.05 | 7.17 | 9.41 | 10.51 |
| 32768 | 27.76 | 173.48 | 164.49 | 11.26 | 18.66 | 18.93 |
| 65536 | 60.39 | 607.82 | 571.15 | 20.79 | 34.62 | 36.73 |

Over the last doubling the row pivot took 3.50× as long in DNA and
1.86× in Excel. All three larger DNA trials (539–608 ms) were slower
than all three smaller trials (153–204 ms). At the largest point median
DNA peak private memory was 55.07 MiB for PIVOTBY and 54.59 MiB for
GROUPBY. The gap is predominantly in time.

[Intersection](https://github.com/DnaCalc/DnaCalc/blob/2940993ea66c521717a89453fc9b4c9bbf62fad6/crates/calc-func/src/catalogue/grouping.rs#L1431)
filters one list of source row numbers by testing membership in the
other with `contains`.
[Each output intersection](https://github.com/DnaCalc/DnaCalc/blob/2940993ea66c521717a89453fc9b4c9bbf62fad6/crates/calc-func/src/catalogue/grouping.rs#L1648)
does this before aggregation. With a single constant column key that
second list contains all R input rows in order. Across all four row
groups each record occurs once. A sequential search can visit
1 + 2 + … + R positions, even though the number of groups never
changes. The increasing cost fits this reading of the source. These
measurements do not establish an exact growth rate.

### Including and excluding the repeated records

In the shape batch a filter controlled by A1 includes the repeats,
excludes them, then includes them again. This changes the expected sum
for key 1 by M, which the formula checks. The output size stays fixed.
At 65,536 repeats and four keys, the row pivot took 707 ms, 116 ms and
688 ms in DNA. Excel took 50 ms, 13 ms and 52 ms. Increasing the number
of output keys to 64 left a large gap between inclusion and exclusion.

| Shape | N | M | DNA edit | Restore | Repeat | Excel edit | Restore | Repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| sum-toggle | 4 | 16384 | 23.75 | 16.79 | 20.18 | 10.16 | 4.16 | 7.84 |
| sum-toggle | 64 | 16384 | 24.98 | 21.49 | 24.13 | 11.54 | 4.32 | 10.69 |
| sum-toggle | 4 | 65536 | 94.99 | 81.25 | 101.96 | 30.94 | 11.55 | 28.30 |
| sum-toggle | 64 | 65536 | 104.84 | 80.27 | 100.36 | 33.11 | 12.58 | 32.94 |
| pivot-toggle | 4 | 16384 | 69.24 | 26.43 | 73.11 | 21.13 | 5.50 | 18.16 |
| pivot-toggle | 64 | 16384 | 64.95 | 29.47 | 62.92 | 17.76 | 6.12 | 13.31 |
| pivot-toggle | 4 | 65536 | 706.56 | 116.38 | 687.52 | 50.44 | 13.28 | 52.30 |
| pivot-toggle | 64 | 65536 | 653.43 | 105.92 | 631.03 | 48.61 | 12.97 | 57.84 |
| across-toggle | 4 | 16384 | 77.63 | 27.01 | 64.11 | 14.80 | 4.90 | 13.72 |
| across-toggle | 64 | 16384 | 62.99 | 32.47 | 65.43 | 13.66 | 4.68 | 13.98 |
| across-toggle | 4 | 65536 | 666.87 | 100.80 | 625.50 | 59.12 | 15.22 | 51.63 |
| across-toggle | 64 | 65536 | 700.58 | 111.18 | 697.09 | 45.06 | 12.74 | 47.40 |

## Reproduction

Run from the repository root in PowerShell 7 on Windows. Each call chooses
a new output folder. The final comment names the CSV batch.

```powershell
cargo build --locked --profile perf -p xtask-harness
$options=@{Grouping=$true;Runs=3;PrivateMiB=768;Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-first,sum-last,sum-switch,text-first,text-last,text-switch,pivot-first,pivot-last,pivot-switch' -Distinct '1024' -Extra '8192' # main
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-first,sum-last' -Distinct '64,256,1024,2048' -Extra '0,512,4096' # sweep
& ./tools/scale-suite/run.ps1 @options -Shapes 'pair-first,pair-last,prefix-first,prefix-last,max-first,max-last,across-first,across-last,unique-first,unique-last' -Distinct '1024' -Extra '4096' # controls
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-first,sum-second,sum-quarter,sum-half,sum-last,text-first,text-second,text-quarter,text-half,text-last' -Distinct '1024' -Extra '8192' # position
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-first,text-first,pivot-first,unique-first' -Distinct '256,1024,2048,4096' -Extra '0' # baseline
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-first,pivot-first,across-first' -Distinct '4' -Extra '4096,16384,32768,65536' # long
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-toggle,pivot-toggle,across-toggle' -Distinct '4,64' -Extra '16384,65536' # shape
```

Measured at checkout `2940993ea66c521717a89453fc9b4c9bbf62fad6`.
Reused the Windows x64 optimized native perf binary built from
`a7b7431a844227367dad3d08ea6b8e28ea4beee8`. The engine, worksheet
functions, workbook code and benchmark paths matched the checkout.
While the suite ran, upstream changed how a single filter flag applies
to multiple rows in `78360eb7a`. These cases either omit the filter or
provide one flag per row. The source links point to the measured checkout.
Harness SHA-256
`DE8E7A4BCF8501E061E3C4EC99C4A772D03840E15BE87002B4A68BBC85E470FB`.
One requested DNA worker. Guarded private Excel 16.0 build 20729
reported 16 calculation threads. Tables show medians of three runs per
point. The CSV uses microseconds and bytes, including timing ranges.
Expect noise on this shared PC, especially for short calls.

Both engines used identical hash-checked workbooks. Each DNA sample
started a fresh process. Open, initial calculation, subsequent full
calculation, writes and save are separate. Writes include dispatch.
Peak private bytes cover the process through saved-file checks. Excel
opened read-only, warmed up and ran CalculateFull. It recalculated
automatically on each write. Its timings include COM. Formula work
includes extracting the result column and any adjustment inside B1.
Generation and external checks are outside calculation timers. This
family does not measure navigation or Excel memory.

All 279 paired samples across 86 distinct configurations passed.
Seven configurations repeat across batches. Verified generated sheet
XML, workbook hashes, every output value, one published DNA anchor
per calculation, saved caches, reopened calculations, Excel's blank
cell below the spill, private desktop guards and medians. Maximum DNA
peak private memory was 88.62 MiB.
