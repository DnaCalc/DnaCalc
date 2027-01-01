# One text cell changes how UNIQUE scales

At 8,192 distinct IDs a single change in the **last label** raised DNA's
median full calculation from **20.9 to 374.4 ms**. Excel took 4.44 and
4.31 ms on those files. This is a narrow trigger involving particular
Arabic presentation forms. The ordinary combining marks were fast.

[How the workbooks are built](README.md#unique-with-mixed-numeric-and-text-keys) · [Medians and ranges](unique-68d3e9c28.csv)

## Identical numeric results, different labels

Each row has a unique numeric ID in C and a text label in D. All labels
are B except the last. B1 spills `INDEX(UNIQUE(C1:D8192),0,1)+$A$1`.
The ID column alone distinguishes every row. Comparing the labels is
unnecessary to decide which rows survive. The edit changes A1 from 1
to 2, leaving the table untouched.

Median full calculation in milliseconds, one copy of the input.

| Last label | DNA 512 | DNA 2,048 | DNA 8,192 | Excel 8,192 |
| --- | ---: | ---: | ---: | ---: |
| Latin A | 2.04 | 5.45 | 26.37 | 3.69 |
| U+0651 | 1.53 | 9.15 | 20.87 | 4.44 |
| U+FE7D | 2.29 | 26.77 | 374.39 | 4.31 |
| U+064E U+0651 | 1.45 | 4.58 | 19.52 | 4.03 |
| U+FC60 | 2.65 | 22.40 | 511.84 | 4.12 |
| U+FE7D on sheet, only IDs passed to UNIQUE | 1.06 | 3.88 | 17.39 | 3.81 |

With U+FE7D, the 4× increase from 2,048 to 8,192 rows cost 14× as much.
At 8,192 rows its three full times were 370–453 ms, compared with
18–30 ms for U+0651. The A1 edit took 428 vs 23 ms. U+FC60 gave a second
example with the same behaviour. This was also visible on the first
calculation. The table uses the subsequent full calculation to separate
it from initial setup.

## Why the entire table is affected

[UNIQUE](../../crates/calc-func/src/catalogue/arrays.rs#L1095) collects the
keys for **all** rows into one optional vector. A single unavailable
[text key](../../crates/calc-func/src/catalogue/comparison.rs#L462)
can prevent construction of the entire key vector. The routine then gives
every row the same bucket and checks previous representatives one by one.
At 8,192 distinct IDs the loop implies 33,550,336 candidate comparisons
instead of separate buckets for distinct numeric IDs.

The [comparison code](../../crates/calc-func/src/catalogue/comparison/sort_key.rs#L483)
can compare some presentation forms as their underlying marks even when
their direct key is unavailable. This explains how the output can stay
correct while the grouping work becomes quadratic. Candidate counts come
from the source, not runtime instrumentation.

## Position, axis and duplicates

At 4,096 IDs, placing U+FE7D on the first row took 163 ms. Placing it
last took 175 ms in the copies batch. The same effect survived changing
the key order, deduplicating columns and requesting exactly-once rows.

| One copy, 4,096 IDs | DNA U+0651 | DNA U+FE7D | Excel U+0651 | Excel U+FE7D |
| --- | ---: | ---: | ---: | ---: |
| Text first | 18.94 | 357.7 | 3.25 | 3.39 |
| By column | 19.08 | 143.1 | 2.68 | 2.95 |
| Exactly once | 12.13 | 134.0 | 2.50 | 2.80 |

At fixed input length of 4,096 rows, repeating 1,024 distinct IDs four
times took 42 ms with U+FE7D. Giving every row a distinct ID took 175 ms.
At fixed output length of 4,096 IDs, repeating the input block four
times raised that to 640 ms, against 34 ms with U+0651. This fits a search
through the distinct representatives already seen.

## When the text decides the result

The paired cases use two input blocks of 4,096 IDs. The last ID appears
with the mark between the letters a and b. The second block either repeats
the same text or uses a different representation of the mark. The number
of groups controls the starting value of the spill. Both engines returned
4,096 groups for U+0651 paired with U+FE7D and for U+064E U+0651 paired
with U+FC60. Changing the leading a to c produced 4,097 groups as expected.
The medial spelling took 210 ms in DNA versus 16 ms for the repeated
combining mark. The corresponding Excel medians were 4.21 and 4.87 ms.

Across all four batches, 54 configurations passed three paired repetitions
each. Every expected spill value was checked after calculation and the edit.
DNA also checked the saved cache and the recalculated result on reopening.
Excel checked that the next cell was empty. The DNA fan oracle checks the
expected output range only.

## Reproduction

Run at the repository root in Windows PowerShell 7. Use new output
directories. See [run limits and axes](README.md#unique-with-mixed-numeric-and-text-keys).

```powershell
cargo build --locked --profile perf -p xtask-harness
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Unique -Shapes 'latin,shadda,medial,id-only,expanded,ligature' -Distinct '512,2048,8192' -Copies 1 -Runs 3 -Excel -Out target/unique-keys
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Unique -Shapes 'medial-first,text-shadda,text-medial,axis-shadda,axis-medial,once-shadda,once-medial' -Distinct '1024,4096' -Copies 1 -Runs 3 -Excel -Out target/unique-orders
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Unique -Shapes 'shadda,medial' -Distinct '256,1024,4096' -Copies '1,4' -Runs 3 -Excel -Out target/unique-copies
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Unique -Shapes 'paired-shadda,paired-medial,paired-expanded,paired-ligature,paired-distinct' -Distinct '512,4096' -Copies 2 -Runs 3 -Excel -Out target/unique-paired
```

The checkout was 8f5c7ec3a. These measurements reused the optimized
[68d3e9c28 engine](https://github.com/DnaCalc/DnaCalc/commit/68d3e9c28207c9ec1c0960e315e6f7d79222f58f)
with the initial scale harness, SHA-256
`306de7701892528324b5012f5d0d951488ffffd4d2b42cc59320975b58a13b89`.
The calculation engine, formula evaluator and function sources matched
the checkout. Host changes concerned copying and Solver. DNA used one
worker per new process. Excel 16.0 build 20729 reported 16 calculation
threads, one private session per batch. Excel times include COM. Compare
the change within each engine. The CSV reports independent medians and
ranges in microseconds. Generation and result checks are outside the
clocks. Open differs between engines. Only DNA measured save. This worker
has a sampled memory limit but no Windows peak memory reading.
