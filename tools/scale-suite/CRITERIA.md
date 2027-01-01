# Conditional aggregates after the first test excludes every row

With 128 COUNTIFS formulas over 2,048 rows, not one row passed the
first condition. Eight further wildcard tests on the same ID column
took DNA **114.46 ms** for full calculation with distinct IDs and
**5.25 ms** with a repeated ID. Excel took **2.32 and 3.04 ms**.
The ID strings were the same length and every pattern matched every ID.
The repeat edit in DNA still took **141.96 versus 6.42 ms**.

A separate problem appears with just **one** condition. On a completely
filled column of ones and twos, `<>2` and `<2` select the same rows.
DNA took much longer with `<>2`, including when an edit switched
between `1` and `<>2` in the same workbook.

## Work after the result is already determined

The first test asks for 3 in a column containing only 1 and 2. In
`miss`, `four` and `eight` the formula applies one, four or eight
wildcard conditions to D after that. The count or sum must always be
zero. In `change` and `pattern` there is one hit at A1 = 1. Editing A1 to
2 removes that hit by changing the first condition or the wildcard.
Restoring 1 must bring it back.

The empty batch holds N = 128 and M = 2,048. Each adjacent pair shows
distinct IDs and one repeated ID. Repeat is the third write, after
restoring A1. All times in ms.

| Shape | DNA full | One ID | DNA repeat | One ID | Excel full | One ID | Excel repeat | One ID |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| counts-miss | 15.51 | 5.22 | 13.31 | 4.87 | 3.07 | 2.44 | 3.15 | 2.81 |
| counts-four | 50.45 | 5.63 | 52.96 | 4.96 | 5.84 | 2.79 | 3.74 | 2.84 |
| counts-eight | 114.46 | 5.25 | 141.96 | 6.42 | 2.32 | 3.04 | 2.99 | 3.17 |
| counts-change | 21.54 | 4.82 | 20.26 | 4.39 | 5.51 | 2.93 | 2.99 | 4.06 |
| counts-pattern | 25.78 | 3.57 | 20.33 | 3.71 | 2.80 | 3.09 | 3.78 | 3.03 |
| sums-miss | 14.35 | 5.46 | 18.34 | 5.79 | 2.79 | 4.17 | 3.49 | 3.50 |
| sums-four | 46.30 | 5.26 | 52.59 | 4.65 | 3.36 | 3.12 | 3.59 | 4.20 |
| sums-eight | 84.37 | 7.30 | 156.21 | 6.38 | 5.75 | 4.44 | 6.76 | 11.10 |
| sums-change | 17.75 | 4.18 | 14.63 | 4.32 | 2.28 | 2.59 | 2.61 | 4.24 |
| sums-pattern | 17.05 | 4.65 | 19.67 | 4.77 | 1.85 | 5.10 | 2.23 | 3.64 |

### Independent changes to formula count and input length

Full calculation of COUNTIFS in the trend batch. Zero, one and eight
count the extra wildcard tests after the failed C test. One ID keeps
all eight tests but repeats the same ID throughout D.

| N readers | M rows | DNA zero | DNA one | DNA eight | DNA one ID | Excel eight | Excel one ID |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 16 | 128 | 0.60 | 0.52 | 1.36 | 1.01 | 2.35 | 2.07 |
| 16 | 512 | 0.73 | 1.00 | 8.59 | 1.51 | 2.30 | 2.22 |
| 16 | 2048 | 1.22 | 3.31 | 18.36 | 3.57 | 3.12 | 3.23 |
| 64 | 128 | 0.97 | 2.19 | 5.02 | 2.73 | 2.22 | 2.76 |
| 64 | 512 | 1.24 | 2.46 | 19.40 | 2.93 | 3.34 | 1.82 |
| 64 | 2048 | 1.80 | 9.34 | 68.03 | 3.77 | 2.35 | 2.80 |
| 256 | 128 | 3.57 | 8.65 | 26.02 | 11.20 | 2.40 | 2.80 |
| 256 | 512 | 4.96 | 10.53 | 57.59 | 10.70 | 2.37 | 3.91 |
| 256 | 2048 | 4.88 | 23.65 | 243.76 | 8.98 | 3.65 | 4.11 |

With distinct IDs and eight tests, increasing both dimensions 16×
raised DNA time from 1.36 to 243.76 ms. At the largest point even the
fastest trial (176.76 ms) exceeded the slowest one-ID trial (12.88 ms)
by over 13×. Median peak private memory was similar at 6.19 and
6.45 MiB respectively. The data support repeated work on combinations
of formulas and IDs. They do not establish an exact exponent.

### Hold the length and all formulas fixed

Only the number of distinct IDs changes here. These are COUNTIFS with
eight wildcard tests in the keys batch, N = 128 and M = 2,048.
The repeat time grows after dispatch. The entire dispatch remains
under 0.4 ms at each median.

| IDs | DNA full | DNA repeat | Of which dispatch | Excel full | Excel repeat |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 7.74 | 5.87 | 0.27 | 3.70 | 3.28 |
| 4 | 6.30 | 6.39 | 0.24 | 3.85 | 3.70 |
| 16 | 6.17 | 7.84 | 0.35 | 4.23 | 4.19 |
| 64 | 6.90 | 7.95 | 0.22 | 3.25 | 3.07 |
| 256 | 15.68 | 16.40 | 0.26 | 3.43 | 3.41 |
| 1024 | 45.23 | 51.34 | 0.32 | 3.02 | 3.31 |
| counts-eight | 108.90 | 125.83 | 0.24 | 4.30 | 6.94 |

The first condition can still make the result zero with a single
non-wildcard test on D. For a numeric criterion against text IDs,
COUNTIFS took 37.91 ms versus 5.06 ms on full calculation with distinct
versus repeated IDs. SUMIFS took 47.59 versus 4.80 ms. Excel took
8.67 versus 8.21 ms and 8.83 versus 8.46 ms respectively. Testing for
the absent word instead of a number reduced the distinct-ID DNA times
to 17.23 and 15.51 ms.

### One survivor and no wildcard

The explore batch has 256 readers, 2,048 input rows and exactly one
match. Replacing the wildcard with the first ID as literal text still
gave a large spread. DNA full calculation with distinct IDs versus
one repeated ID took 24.95 versus 4.65 ms for COUNTIFS, 24.96 versus
3.99 ms for SUMIFS and 29.26 versus 4.43 ms for AVERAGEIFS.
In Excel these three pairs were all between 3.05 and 4.29 ms.

Putting the selective C test first helped but did not remove the cost.
With distinct IDs, DNA COUNTIFS took 23.71 ms with C first and
32.43 ms with the wildcard first. Replacing the D test with a numeric
comparison against the positive amounts in E gave 15.79 ms.

## A criterion that would accept a blank

In the equivalent batch N = 512 and M = 2,048. The first three columns
time a DNA full calculation with a fixed criterion. The flip workbook
uses `IF($A$1=1,1,"<>2")`. All six functions slow down on the first
write, recover on restoration and slow down again on the third write.
The matching row and result stay the same. The effect also occurs with
a constant `<>2` criterion.

| Function family | DNA 1 | DNA `<2` | DNA `<>2` | Flip edit | Restore | Repeat | Excel restore | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| count | 6.96 | 8.56 | 21.83 | 22.44 | 7.56 | 24.29 | 2.99 | 3.38 |
| sum | 9.06 | 8.19 | 121.78 | 62.11 | 11.67 | 58.24 | 4.26 | 4.78 |
| mean | 8.95 | 12.34 | 49.58 | 43.37 | 8.12 | 51.72 | 2.97 | 5.41 |
| counts | 7.47 | 9.32 | 20.83 | 23.65 | 6.33 | 21.11 | 6.60 | 4.77 |
| sums | 6.03 | 7.37 | 48.94 | 53.99 | 8.38 | 55.65 | 4.49 | 3.86 |
| means | 11.63 | 9.67 | 51.66 | 56.78 | 10.92 | 52.72 | 4.54 | 6.55 |

In the dense batch, at 1,024 SUMIF readers the third write with
`<>2` rose from 24.43 to 184.95 ms as the input length grew from
256 to 4,096. With `<2` it stayed between 12 and 14 ms. At the largest
point the **same workbook** took 169.54 ms to switch to `<>2`, 14.54 ms
to restore 1 and 184.95 ms to switch back. Excel took 5.66 and 6.20 ms
on the last two writes.

| N | M | DNA `<2` repeat | Flip edit | Restore | Repeat | Excel restore | Excel repeat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 256 | 1.82 | 2.10 | 1.19 | 1.86 | 2.33 | 2.66 |
| 64 | 1024 | 1.80 | 5.17 | 1.81 | 3.93 | 2.02 | 1.91 |
| 64 | 4096 | 3.59 | 20.58 | 3.09 | 16.94 | 3.12 | 3.70 |
| 256 | 256 | 3.68 | 6.99 | 3.62 | 6.93 | 4.25 | 2.85 |
| 256 | 1024 | 4.87 | 15.88 | 4.80 | 15.35 | 2.91 | 2.36 |
| 256 | 4096 | 4.84 | 66.13 | 4.50 | 55.94 | 3.88 | 3.69 |
| 1024 | 256 | 12.05 | 23.59 | 11.09 | 24.43 | 3.88 | 3.40 |
| 1024 | 1024 | 13.67 | 76.07 | 16.14 | 52.05 | 3.33 | 4.88 |
| 1024 | 4096 | 12.94 | 169.54 | 14.54 | 184.95 | 5.66 | 6.20 |

## Workbook and checks

[Generator](criteria.ps1) · [Shape definitions](README.md#conditional-aggregation-and-distinct-values) · [All medians](criteria-a7b7431a8.csv)

N formulas in B each test the same aggregate against its exact expected
value. Success returns A1 plus the row number, failure returns zero.
Every phase checks every B cell. A1 starts at 1 and goes to 2, back to 1
and then to 2 again. All N formulas must publish on every DNA pass.
For the fixed tests the input edit forces the formula to run again while
its aggregate stays constant. Other tests change a criterion and the
expected aggregate itself.

There are M rows of dense data in all three columns. C holds one 1 and
then twos. D holds text IDs like `item00001x`. E holds amounts starting
at 7 and increasing by one. For the same M, cycling through fewer IDs
keeps every string the same length and leaves every other cell intact.
No inputs are blank. Every criterion combination selects zero or one row.
There are no spreadsheets with volatile functions or spilled arrays in
this family.

## Source leads

* [Reuse across formulas](../../crates/calc-engine/src/lines.rs#L19)
  allows later reads of a range to share cells. [Grouping](../../crates/calc-func/src/call.rs#L224)
  records which cells are alike for criteria.
* [The shared-range path](../../crates/calc-func/src/catalogue/conditional.rs#L617)
  tests each distinct value of the next criterion range **before** retaining
  just the previous matches. An empty list of remaining rows still goes
  through that loop. This permits work proportional to readers × distinct
  IDs × later predicates even when no row can contribute.
* [Numeric comparisons](../../crates/calc-func/src/catalogue/conditional.rs#L1520)
  can try to read each text value as a number for equality.
* A condition such as `<>2` also accepts a hypothetical blank. When the
  first test would accept a blank, [the shortcut declines](../../crates/calc-func/src/catalogue/conditional.rs#L640)
  even if every cell is populated. [The alternative](../../crates/calc-func/src/catalogue/conditional.rs#L948)
  constructs one verdict per populated cell. [Totals and averages](../../crates/calc-func/src/catalogue/conditional.rs#L679)
  may also visit the target range.

These are explanations suggested by the source. The tests time public
operations without counting internal comparisons.

## Reproduction

In PowerShell 7 from the repository root, run each batch in its own
output folder (the default). The final comment names the CSV batch.

```powershell
cargo build --locked --profile perf -p xtask-harness -j 2
$options=@{Criteria=$true;Runs=3;PrivateMiB=768;Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'counts-miss,counts-miss-k1,counts-four,counts-four-k1,counts-eight,counts-eight-k1,counts-change,counts-change-k1,counts-pattern,counts-pattern-k1,sums-miss,sums-miss-k1,sums-four,sums-four-k1,sums-eight,sums-eight-k1,sums-change,sums-change-k1,sums-pattern,sums-pattern-k1' -Readers '128' -Inputs '2048' # empty
& ./tools/scale-suite/run.ps1 @options -Shapes 'count-eq,count-lt,count-ne,count-flip,sum-eq,sum-lt,sum-ne,sum-flip,mean-eq,mean-lt,mean-ne,mean-flip,counts-eq,counts-lt,counts-ne,counts-flip,sums-eq,sums-lt,sums-ne,sums-flip,means-eq,means-lt,means-ne,means-flip' -Readers '512' -Inputs '2048' # equivalent
& ./tools/scale-suite/run.ps1 @options -Shapes 'counts-wild,counts-wild-k1,counts-negative,counts-negative-k1,counts-reverse,counts-reverse-k1,counts-exact,counts-exact-k1,counts-number,sums-wild,sums-wild-k1,sums-negative,sums-negative-k1,sums-reverse,sums-reverse-k1,sums-exact,sums-exact-k1,sums-number,means-wild,means-wild-k1,means-negative,means-negative-k1,means-reverse,means-reverse-k1,means-exact,means-exact-k1,means-number' -Readers '256' -Inputs '2048' # explore
& ./tools/scale-suite/run.ps1 @options -Shapes 'counts-none,counts-miss,counts-eight,counts-eight-k1' -Readers '16,64,256' -Inputs '128,512,2048' # trend
& ./tools/scale-suite/run.ps1 @options -Shapes 'counts-none,counts-miss,counts-four,counts-eight-k1,counts-eight-k4,counts-eight-k16,counts-eight-k64,counts-eight-k256,counts-eight-k1024,counts-eight,counts-numeric,counts-numeric-k1,counts-text,counts-text-k1,sums-none,sums-numeric,sums-numeric-k1,sums-text,sums-text-k1' -Readers '128' -Inputs '2048' # keys
& ./tools/scale-suite/run.ps1 @options -Shapes 'sum-lt,sum-flip' -Readers '64,256,1024' -Inputs '256,1024,4096' # dense
```

Windows x64 native perf build at
`a7b7431a844227367dad3d08ea6b8e28ea4beee8`. Harness SHA-256
`DE8E7A4BCF8501E061E3C4EC99C4A772D03840E15BE87002B4A68BBC85E470FB`.
One requested DNA worker. Guarded private Excel 16.0 build 20729 reported
16 calculation threads. The same hash-checked workbook went to both.
Each table gives medians of three trials per point in milliseconds.
CSV units are microseconds and bytes. Minima and maxima show run-to-run
variation on a shared PC. Compare trends and matched controls within each
engine. Short Excel calls include COM overhead.

Each DNA sample starts a fresh process. Import, first calculation, the
following full calculation, writes and save are separate. Writes include
dispatch. Checks and workbook generation are outside calculation timers.
The in-cell check is part of the calculation. Excel opened read-only,
warmed up, ran CalculateFull, then recalculated automatically on each A1
write. Process memory is the DNA lifetime peak including saved-file checks.
This family does not measure Excel memory or navigation.

All 432 paired runs across 140 distinct configurations passed. Four
configurations repeat across batches. Verified worksheet XML and file
hashes, all output values, DNA publication counts, saved caches and
reopened results, private desktop guards and medians. The largest DNA
process peak was 11.69 MiB private.
