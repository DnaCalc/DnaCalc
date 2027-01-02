# What a blank cell costs beside array formulas

[Generator](reach.ps1) · [Parameters](README.md#reading-blanks-near-array-formulas) · [All measurements](reach-468eeaaf3.csv)

## Adding a blank or a zero

With 128 formulas adding the same empty cell to their results and
256 one-cell dynamic arrays to its left, a repeated A1 edit took
**217.49 ms** in DNA. Storing zero in that one cell brought it to
**0.73 ms**. Excel took 1.02 and 1.11 ms respectively. None of the arrays
changed or produced spill children. The readers returned the same
numbers and DNA published the same number of results.

N counts the readers in column B. M counts the independent formulas
beginning in E1, one every second column. All M return 1. The readers
calculate the row number plus A1 plus a term expected to be zero.
B1 also checks a separate helper in C2. The probe is the cell used
to calculate that zero term.

* `left` reads D1. `right` reads the first empty cell after the formulas.
  `literal` puts a stored zero there and `calc` puts the formula `=0` there.
* `array`, `cse` and `plain` store the same formula `=1` as a dynamic
  array, a legacy array and an ordinary cell. `one` uses SEQUENCE(1).
* `once` moves A1 plus the probe into C3, so the N readers share one
  lookup. `is` uses ISFORMULA instead of adding the blank.

The tables give medians of three trials in milliseconds. Repeat is the
last change in 1 → 2 → 1 → 2. Published is the number of DNA results
published on each edit, including any helpers. Parentheses give requested
DNA workers. A dash means no four-worker replay for that setting.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-array-right` | 128 | 256 | 128 | 209.85 | 1.13 | 217.49 | 217.12 | 1.02 |
| `read-array-left` | 128 | 256 | 128 | 1.65 | 1.06 | 1.05 | 1.16 | 1.45 |
| `literal-array-right` | 128 | 256 | 128 | 1.28 | 1.61 | 0.73 | 0.69 | 1.11 |
| `calc-array-right` | 128 | 256 | 128 | 1.31 | 1.21 | 0.78 | – | 1.31 |
| `read-array-right-once` | 128 | 256 | 129 | 3.13 | 1.00 | 2.30 | 2.36 | 1.28 |
| `read-one-right` | 128 | 256 | 128 | 209.12 | 1.01 | 204.27 | – | 1.24 |
| `read-cse-right` | 128 | 256 | 128 | 1.66 | 1.13 | 1.11 | 1.09 | 1.00 |
| `read-plain-right` | 128 | 256 | 128 | 1.82 | 0.99 | 1.44 | – | 1.13 |
| `is-array-right` | 128 | 256 | 128 | 1.76 | 1.14 | 1.22 | 1.39 | 1.19 |

For blank and zero the dispatch portions of the repeat were
0.18 and 0.12 ms. Full calculations took 209.85 and 1.28 ms.

All three single-worker repeat times for the blank were 214.50–285.72 ms.
With zero they were 0.70–0.73 ms. Reading a blank to the **left**
of the arrays instead took 1.05 ms. With four workers requested, the
right-side blank took 217.12 ms, essentially the same as with one worker.

## Vary readers and possible spill sources independently

With M = 128, increasing N from 8 to 32 to 128 raised repeat time
from 4.89 to 18.20 to 76.86 ms. With N fixed at 48, increasing M
from 64 to 256 to 512 took it from 10.63 to 74.34 to 227.45 ms.
At M = 512, using one helper to read the blank brought it to 5.26 ms.
The growth with M in this range was faster than proportional.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-array-right` | 8 | 128 | 8 | 5.34 | 1.25 | 4.89 | – | 1.35 |
| `read-array-left` | 8 | 128 | 8 | 0.54 | 1.16 | 0.14 | – | 1.34 |
| `read-array-right-once` | 8 | 128 | 9 | 1.08 | 1.05 | 0.79 | – | 1.17 |
| `read-array-right` | 32 | 128 | 32 | 19.40 | 0.96 | 18.20 | – | 1.40 |
| `read-array-left` | 32 | 128 | 32 | 0.73 | 0.88 | 0.41 | – | 1.08 |
| `read-array-right-once` | 32 | 128 | 33 | 1.67 | 1.07 | 1.02 | – | 1.21 |
| `read-array-right` | 128 | 4 | 128 | 2.40 | 0.96 | 2.65 | – | 1.04 |
| `read-array-left` | 128 | 4 | 128 | 1.13 | 1.05 | 1.09 | – | 1.12 |
| `read-array-right-once` | 128 | 4 | 129 | 0.66 | 1.02 | 0.73 | – | 1.22 |
| `read-array-right` | 128 | 32 | 128 | 12.05 | 1.21 | 12.44 | – | 1.45 |
| `read-array-left` | 128 | 32 | 128 | 1.18 | 1.02 | 1.20 | – | 1.24 |
| `read-array-right-once` | 128 | 32 | 129 | 0.83 | 0.85 | 0.82 | – | 1.19 |
| `read-array-right` | 128 | 128 | 128 | 82.53 | 1.16 | 76.86 | – | 1.19 |
| `read-array-left` | 128 | 128 | 128 | 1.39 | 1.04 | 1.11 | – | 1.19 |
| `read-array-right-once` | 128 | 128 | 129 | 1.60 | 1.05 | 1.42 | – | 1.27 |

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-array-right` | 48 | 1 | 48 | 0.61 | 0.97 | 0.61 | – | 1.18 |
| `read-array-right-once` | 48 | 1 | 49 | 0.32 | 1.26 | 0.25 | – | 1.42 |
| `read-array-right` | 48 | 16 | 48 | 2.38 | 1.49 | 2.52 | – | 1.36 |
| `read-array-right-once` | 48 | 16 | 49 | 0.45 | 1.03 | 0.39 | – | 1.30 |
| `read-array-right` | 48 | 64 | 48 | 11.44 | 1.09 | 10.63 | – | 1.07 |
| `read-array-right-once` | 48 | 64 | 49 | 0.70 | 1.12 | 0.56 | – | 1.12 |
| `read-array-right` | 48 | 256 | 48 | 79.41 | 1.14 | 74.34 | – | 1.94 |
| `read-array-right-once` | 48 | 256 | 49 | 2.52 | 1.05 | 2.04 | – | 1.33 |
| `read-array-right` | 48 | 512 | 48 | 240.71 | 1.75 | 227.45 | – | 1.57 |
| `read-array-right-once` | 48 | 512 | 49 | 7.64 | 1.08 | 5.26 | – | 2.20 |

## Which side of the probe matters

Keep all 128 arrays fixed. Move the blank right through the gaps.
The number after `p` is the number of array formulas to its left.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-array-left` | 128 | 128 | 128 | 1.32 | 1.17 | 1.12 | – | 1.09 |
| `read-array-p1` | 128 | 128 | 128 | 1.71 | 1.23 | 1.50 | – | 1.16 |
| `read-array-p2` | 128 | 128 | 128 | 2.13 | 1.08 | 2.25 | – | 1.35 |
| `read-array-p15` | 128 | 128 | 128 | 7.76 | 1.09 | 6.58 | – | 1.39 |
| `read-array-p16` | 128 | 128 | 128 | 6.83 | 1.08 | 7.38 | – | 1.31 |
| `read-array-p17` | 128 | 128 | 128 | 6.93 | 1.11 | 6.64 | – | 1.24 |
| `read-array-p31` | 128 | 128 | 128 | 12.87 | 1.04 | 11.81 | – | 1.28 |
| `read-array-p32` | 128 | 128 | 128 | 11.88 | 1.03 | 11.98 | – | 1.19 |
| `read-array-p33` | 128 | 128 | 128 | 12.53 | 1.27 | 12.73 | – | 1.15 |
| `read-array-p64` | 128 | 128 | 128 | 44.12 | 1.44 | 32.64 | – | 1.68 |
| `read-array-p127` | 128 | 128 | 128 | 78.23 | 1.02 | 79.80 | – | 1.31 |
| `read-array-right` | 128 | 128 | 128 | 81.27 | 0.94 | 81.22 | – | 1.16 |

With the arrays moved down to row 2, a blank directly above their
reach gives another control. The `r` suffix chooses the probe row.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-lower-right` | 64 | 128 | 64 | 1.26 | 1.00 | 0.94 | – | 1.12 |
| `read-lower-right-r2` | 64 | 128 | 64 | 39.27 | 1.08 | 46.02 | – | 1.33 |
| `read-lower-right-r3` | 64 | 128 | 64 | 39.60 | 1.05 | 40.25 | – | 1.29 |
| `read-array-right` | 64 | 128 | 64 | 44.62 | 1.08 | 39.12 | – | 1.19 |
| `read-array-right-r2` | 64 | 128 | 64 | 41.33 | 1.72 | 37.43 | – | 1.09 |
| `read-array-right-r257` | 64 | 128 | 64 | 39.30 | 1.02 | 40.32 | – | 1.11 |

## Same formulas, same blank, different layout

Here there are always 256 independent one-cell dynamic arrays and 64
readers of the same cell in row 257, column 516. `stack` puts all
formulas in column E. `tileK` puts them in K alternating columns and
256/K rows. The first and last array cells are still checked by C2.
Using 1, 16, 64, 128 and 256 occupied columns gave 1.14, 4.56, 16.63,
38.40 and 106.98 ms respectively.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-stack-right-r257` | 64 | 256 | 64 | 1.53 | 1.40 | 1.14 | 0.98 | 1.62 |
| `read-tile2-right-r257` | 64 | 256 | 64 | 1.68 | 1.25 | 1.19 | – | 1.83 |
| `read-tile4-right-r257` | 64 | 256 | 64 | 2.36 | 1.05 | 1.63 | – | 1.28 |
| `read-tile8-right-r257` | 64 | 256 | 64 | 3.03 | 1.20 | 2.31 | – | 1.16 |
| `read-tile16-right-r257` | 64 | 256 | 64 | 5.06 | 1.47 | 4.56 | 3.44 | 1.31 |
| `read-tile32-right-r257` | 64 | 256 | 64 | 7.80 | 1.19 | 7.07 | – | 1.36 |
| `read-tile64-right-r257` | 64 | 256 | 64 | 16.26 | 0.97 | 16.63 | – | 1.26 |
| `read-tile128-right-r257` | 64 | 256 | 64 | 44.13 | 1.23 | 38.40 | 40.15 | 1.26 |
| `read-array-right-r257` | 64 | 256 | 64 | 108.28 | 1.15 | 106.98 | 103.60 | 1.30 |
| `read-stack-left-r257` | 64 | 256 | 64 | 1.17 | 1.18 | 0.79 | – | 1.16 |
| `literal-array-right-r257` | 64 | 256 | 64 | 1.05 | 1.14 | 0.56 | – | 1.20 |

## Other ways to read the blank

`blank` checks ISBLANK. `total` and `count` use SUM and COUNTBLANK.
`indirect` and `offset` construct the reference. `row` checks its
coordinate. `text` tests FORMULATEXT on the blank, handling #N/A.
`shown` checks the length of the formula `=0`.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-array-right` | 64 | 128 | 64 | 38.58 | 1.31 | 42.30 | – | 1.47 |
| `literal-array-right` | 64 | 128 | 64 | 0.68 | 1.04 | 0.39 | – | 1.16 |
| `calc-array-right` | 64 | 128 | 64 | 0.83 | 0.84 | 0.48 | – | 1.09 |
| `blank-array-right` | 64 | 128 | 64 | 41.49 | 1.14 | 38.72 | – | 1.16 |
| `is-array-right` | 64 | 128 | 64 | 0.96 | 1.29 | 0.54 | – | 1.35 |
| `value-array-right` | 64 | 128 | 64 | 0.91 | 1.05 | 0.63 | – | 1.06 |
| `has-array-right` | 64 | 128 | 64 | 0.85 | 1.16 | 0.61 | – | 1.22 |
| `text-array-right` | 64 | 128 | 64 | 1.99 | 1.04 | 1.29 | – | 1.21 |
| `shown-array-right` | 64 | 128 | 64 | 1.25 | 1.20 | 0.88 | – | 1.32 |
| `total-array-right` | 64 | 128 | 64 | 46.19 | 1.12 | 39.28 | – | 1.30 |
| `count-array-right` | 64 | 128 | 64 | 40.34 | 1.28 | 38.92 | – | 1.30 |
| `indirect-array-right` | 64 | 128 | 64 | 40.99 | 1.35 | 39.58 | – | 1.47 |
| `offset-array-right` | 64 | 128 | 64 | 40.94 | 1.37 | 36.70 | – | 1.15 |
| `row-array-right` | 64 | 128 | 64 | 1.02 | 1.05 | 0.51 | – | 1.25 |

## Distance and intervening zeros

With 48 arrays the nearest right-hand probe is column 100. The `x`
suffix gives an absolute column number. `wall` adds one stored zero
between the last possible producer and the blank, and `fill` adds
one immediately after each producer. The probe remains empty.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-array-right` | 32 | 48 | 32 | 6.43 | 1.82 | 6.96 | – | 1.31 |
| `read-array-x256` | 32 | 48 | 32 | 6.48 | 1.12 | 6.73 | – | 1.15 |
| `read-array-x256-wall` | 32 | 48 | 32 | 6.99 | 1.00 | 6.58 | – | 1.33 |
| `read-array-x256-fill` | 32 | 48 | 32 | 7.37 | 1.16 | 6.06 | – | 1.92 |
| `read-array-x2048` | 32 | 48 | 32 | 5.40 | 0.93 | 5.34 | – | 1.13 |
| `read-array-x16384` | 32 | 48 | 32 | 5.50 | 1.00 | 4.98 | – | 1.39 |
| `read-array-x16384-wall` | 32 | 48 | 32 | 5.35 | 1.00 | 7.02 | – | 1.12 |
| `read-array-x16384-fill` | 32 | 48 | 32 | 5.97 | 0.96 | 5.11 | – | 1.15 |
| `read-array-x16384-r4096` | 32 | 48 | 32 | 6.94 | 0.93 | 6.60 | – | 1.22 |
| `read-array-x16384-once` | 32 | 48 | 33 | 0.68 | 0.98 | 0.58 | – | 1.25 |
| `read-array-right-r4096` | 32 | 48 | 32 | 4.99 | 0.93 | 5.03 | – | 1.09 |

## Moving unrelated zeros down one row

Leave XFD1 blank, with 32 readers and 32 one-cell dynamic array formulas.
Put 512 literal zeros on another row, one every 16 columns starting in
column 273. Nothing in the workbook refers to those zeros. Moving them
from row 256 to row 257 reduced DNA's repeat edit from **61.34 to
3.30 ms**. The individual runs were 54.99–64.81 and 3.28–3.52 ms.
Excel took 1.34 and 1.37 ms.
Packing the same 512 zeros side by side on row 256 took 13.61 ms in DNA.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-array-x16384` | 32 | 32 | 32 | 3.95 | 1.23 | 3.35 | 3.19 | 1.15 |
| `read-array-x16384-spread16at256` | 32 | 32 | 32 | 8.34 | 1.19 | 8.81 | – | 1.25 |
| `read-array-x16384-spread64at256` | 32 | 32 | 32 | 14.55 | 1.60 | 15.71 | – | 1.21 |
| `read-array-x16384-spread256at256` | 32 | 32 | 32 | 35.88 | 1.29 | 35.67 | – | 1.72 |
| `read-array-x16384-spread512at256` | 32 | 32 | 32 | 54.52 | 1.15 | 61.34 | 55.85 | 1.34 |
| `read-array-x16384-pack512at256` | 32 | 32 | 32 | 13.71 | 2.22 | 13.61 | 13.76 | 1.16 |
| `read-array-x16384-spread512at257` | 32 | 32 | 32 | 3.28 | 1.28 | 3.30 | 3.28 | 1.37 |
| `read-cse-x16384-spread512at256` | 32 | 32 | 32 | 0.46 | 1.42 | 0.35 | – | 1.77 |
| `literal-array-x16384-spread512at256` | 32 | 32 | 32 | 0.34 | 1.20 | 0.27 | – | 1.57 |

With 256 spaced zeros, moving just one row again separated the two
groups. Rows 2, 128, 255 and 256 took 34.70–42.35 ms. Rows 257, 258
and 512 took 3.38–3.65 ms. The CSV also gives the corresponding
512-zero tests with only one potential spill producer.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `read-array-x16384-spread256at2` | 32 | 32 | 32 | 33.63 | 0.91 | 34.70 | – | 1.23 |
| `read-array-x16384-spread256at128` | 32 | 32 | 32 | 38.48 | 1.25 | 37.73 | – | 1.24 |
| `read-array-x16384-spread256at255` | 32 | 32 | 32 | 32.84 | 1.01 | 38.73 | – | 1.27 |
| `read-array-x16384-spread256at256` | 32 | 32 | 32 | 36.79 | 1.89 | 42.35 | – | 1.30 |
| `read-array-x16384-spread256at257` | 32 | 32 | 32 | 3.49 | 1.16 | 3.38 | – | 1.40 |
| `read-array-x16384-spread256at258` | 32 | 32 | 32 | 3.72 | 1.03 | 3.65 | – | 1.13 |
| `read-array-x16384-spread256at512` | 32 | 32 | 32 | 3.75 | 2.52 | 3.55 | – | 1.45 |
| `read-array-x16384-pack256at256` | 32 | 32 | 32 | 9.59 | 1.29 | 10.66 | – | 1.26 |

## A separate effect from the tallest array on the sheet

ISFORMULA on the same blank in row 64 took **13.18 and 32.71 ms** on repeat
when a legacy array in column C grew from 63 to 64 rows. Excel took
1.60 and 1.34 ms. The array begins at C5 and never covers the probe.
All 3,072 row-one formulas here are legacy one-cell arrays. The
additional array returns 1 through its height, and C2 checks its total.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `is-cse-right-r64-here63` | 1536 | 3072 | 1536 | 22.71 | 2.15 | 13.18 | 7.14 | 1.60 |
| `is-cse-right-r64-here64` | 1536 | 3072 | 1536 | 40.66 | 2.35 | 32.71 | 13.03 | 1.34 |
| `is-cse-right-r64-here65` | 1536 | 3072 | 1536 | 39.57 | 1.98 | 32.37 | 11.74 | 1.41 |
| `is-cse-right-r64-away64` | 1536 | 3072 | 1536 | 21.07 | 2.09 | 10.89 | 7.11 | 1.63 |
| `is-cse-right-r64-spill64` | 1536 | 3072 | 1536 | 43.80 | 2.16 | 31.01 | 13.47 | 1.43 |
| `is-cse-left-r64-here64` | 1536 | 3072 | 1536 | 41.27 | 2.32 | 33.65 | – | 1.31 |
| `is-plain-right-r64-here64` | 1536 | 3072 | 1536 | 19.44 | 1.59 | 10.57 | 6.39 | 1.84 |
| `is-cse-right-r63-here64` | 1536 | 3072 | 1536 | 43.96 | 2.43 | 33.01 | – | 2.12 |
| `is-cse-right-r65-here64` | 1536 | 3072 | 1536 | 20.67 | 1.86 | 11.83 | – | 1.28 |

`away64` moves the extra array to another sheet. `spill64` uses
a dynamic SEQUENCE on the original sheet. In the `plain` control
the 3,072 formulas in row 1 are ordinary cells. Moving the probe one
row down while keeping height 64 took the repeat from 32.71 to
11.83 ms. Moving left within row 64 still took 33.65 ms, unlike the
dynamic array case above.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `is-cse-right-r64-here63` | 128 | 4096 | 128 | 14.46 | 2.38 | 1.03 | – | 1.30 |
| `is-cse-right-r64-here64` | 128 | 4096 | 128 | 16.47 | 2.09 | 3.44 | – | 1.41 |
| `is-cse-right-r64-here63` | 512 | 4096 | 512 | 16.54 | 2.87 | 4.27 | – | 1.36 |
| `is-cse-right-r64-here64` | 512 | 4096 | 512 | 27.79 | 2.56 | 12.96 | – | 1.38 |
| `is-cse-right-r64-here63` | 2048 | 128 | 2048 | 15.69 | 1.49 | 17.69 | – | 1.63 |
| `is-cse-right-r64-here64` | 2048 | 128 | 2048 | 17.31 | 1.28 | 16.52 | – | 1.51 |
| `is-cse-right-r64-here63` | 2048 | 1024 | 2048 | 18.34 | 1.82 | 16.65 | – | 1.54 |
| `is-cse-right-r64-here64` | 2048 | 1024 | 2048 | 27.85 | 1.53 | 23.16 | – | 1.25 |
| `is-cse-right-r64-here63` | 2048 | 4096 | 2048 | 27.46 | 2.64 | 15.50 | – | 1.56 |
| `is-cse-right-r64-here64` | 2048 | 4096 | 2048 | 60.52 | 2.55 | 50.72 | – | 1.77 |

With M = 4,096, the repeat penalty for adding one row to the marker
rose from 2.41 ms for 128 readers to 35.22 ms for 2,048. The effect
also appears in row 2 when the marker grows from one to two cells,
even though it starts three rows **below** that probe. `value` tests
ISFORMULA on a stored zero. `has` tests it on the formula `=0`.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `is-cse-right-r2-here2` | 1024 | 3072 | 1024 | 31.89 | 1.94 | 22.87 | – | 1.37 |
| `value-cse-right-r2-here2` | 1024 | 3072 | 1024 | 29.87 | 2.27 | 21.86 | – | 1.48 |
| `has-cse-right-r2-here2` | 1024 | 3072 | 1024 | 19.18 | 2.34 | 9.85 | – | 1.57 |
| `shown-cse-right-r2-here2` | 1024 | 3072 | 1024 | 34.83 | 3.79 | 26.11 | – | 3.77 |
| `text-cse-right-r2-here2` | 1024 | 3072 | 1024 | 30.30 | 2.74 | 21.53 | – | 2.04 |
| `read-cse-right-r2-here2` | 1024 | 3072 | 1024 | 26.81 | 2.30 | 16.65 | – | 1.50 |
| `literal-cse-right-r2-here2` | 1024 | 3072 | 1024 | 14.89 | 2.05 | 6.04 | – | 1.21 |
| `blank-cse-right-r2-here2` | 1024 | 3072 | 1024 | 31.50 | 1.77 | 18.27 | – | 1.41 |

The CSV also includes probes in rows 2, 10 and 512 (`visible`),
the same two-row comparison with two other array counts (`heights`)
and a helper that sums all M formulas and the gaps between them
(`audit`). For 32 ISFORMULA readers and 256 dynamic arrays, changing
only the C2 check from the endpoints to SUM over the whole row of
arrays and gaps raised the publication count from 32 to 33 and
repeat time from 0.39 to 5.49 ms. Publication counts alone do not
establish which individual formulas ran.

## Where to look

* [Reading a cell](../../crates/calc-engine/src/read.rs#L2877) can return
  a stored value or formula immediately. For an empty cell, DNA considers
  possible spills. Its [column index](../../crates/calc-engine/src/state.rs#L307)
  traverses the occupied spill columns up to the requested column.
  For a one-cell read it selects at most the nearest anchor at or above
  that row per column. [Tracking which producers could invalidate a
  blank](../../crates/calc-engine/src/contract.rs#L1702) uses the same
  search. [Testing a candidate](../../crates/calc-engine/src/contract.rs#L2263)
  can involve checking the rectangle from the anchor to the blank for
  other inputs. Repeating the lookup N times across M eligible columns
  permits N × M candidate visits, even with no actual spill children.
* [Cell storage](../../crates/calc-doc-model/src/cells.rs#L17) uses
  256-row × 16-column pages. The [occupied-cell iterator](../../crates/calc-doc-model/src/cells.rs#L722)
  prepares a cursor for each relevant page in a page row before returning
  the first cell. With data in row 256, those extra pages share the
  probe's page row. At row 257 they do not. This predicts the observed
  break and why packing the zeros into fewer pages helps.
* [ISFORMULA and FORMULATEXT](../../crates/calc-engine/src/read.rs#L3369)
  can ask [which array contains a cell](../../crates/calc-doc-model/src/definitions.rs#L1585).
  The [start of the search](../../crates/calc-doc-model/src/definitions.rs#L579)
  depends on the tallest recorded array on that sheet. For a probe in
  row 64, height 63 starts at row 2 and height 64 starts at row 1.
  A marker beginning in C5 can therefore bring every row-one anchor
  into the search even though the marker never covers the probe.

These are source-based explanations. The measurements do not directly
count candidates or attribute time to particular functions.

## Verification and reproduction

The 804 paired trials covered 268 batch settings and
263 distinct shape and size combinations. Four-worker replays added
78 DNA trials. All regenerated fixture hashes matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. Excel checked the cell after the
results was blank. DNA checked the saved values on reopening and after
recalculation. First and full publication counts matched the formula
anchor counts. No navigation was timed.

* Windows, optimized native perf build from `468eeaaf3`.
  SHA-256 `6D6D116D4FB933F08729B0A9DAB00666C60AA57242E7AB0EB27AFB531158824B`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 21.4 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one private session for all paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-ReachBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -ArrayReach -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/reach-$Id"
}
Invoke-ReachBatch grid '8,32,128' '4,32,128' 'read-array-right,read-array-left,literal-array-right,read-array-right-once,read-cse-right,read-plain-right' 1
Invoke-ReachBatch big '128' '256' 'read-array-right,read-array-left,literal-array-right,calc-array-right,read-array-right-once,read-one-right,read-cse-right,read-plain-right,is-array-right' 1
Invoke-ReachBatch width '48' '1,2,8,16,64,256,512' 'read-array-right,read-array-left,read-array-right-once' 1
Invoke-ReachBatch position '128' '128' 'read-array-left,read-array-p1,read-array-p2,read-array-p15,read-array-p16,read-array-p17,read-array-p31,read-array-p32,read-array-p33,read-array-p64,read-array-p127,read-array-right' 1
Invoke-ReachBatch rows '64' '128' 'read-lower-right,read-lower-right-r2,read-lower-right-r3,read-array-right,read-array-right-r2,read-array-right-r3,read-array-right-r64,read-array-right-r257' 1
Invoke-ReachBatch tiles '64' '256' 'read-stack-right-r257,read-tile2-right-r257,read-tile4-right-r257,read-tile8-right-r257,read-tile16-right-r257,read-tile32-right-r257,read-tile64-right-r257,read-tile128-right-r257,read-array-right-r257,read-stack-left-r257,literal-array-right-r257' 1
Invoke-ReachBatch op '64' '8,128' 'read-array-right,literal-array-right,calc-array-right,blank-array-right,is-array-right,value-array-right,has-array-right,text-array-right,shown-array-right,total-array-right,count-array-right,indirect-array-right,offset-array-right,row-array-right' 1
Invoke-ReachBatch gap '32' '1,48' 'read-array-right,read-array-x256,read-array-x256-wall,read-array-x256-fill,read-array-x2048,read-array-x16384,read-array-x16384-wall,read-array-x16384-fill,read-array-x16384-r4096,read-array-x16384-once,read-array-right-r4096' 1
Invoke-ReachBatch audit '32' '8,64,256' 'is-array-right,is-array-right-audit,is-plain-right-audit,is-cse-right-audit,is-one-right-audit,is-stack-right-audit' 1
Invoke-ReachBatch heights '1024' '64,2048' 'read-cse-right-r2,read-cse-right-r2-here2,read-cse-right-r2-away2,read-plain-right-r2-here2,is-cse-right-r2,is-cse-right-r2-here2,is-cse-left-r2-here2,is-cse-right-r2-away2,is-cse-right-r2-spill2' 1
Invoke-ReachBatch cutoff '1536' '3072' 'is-cse-right-r64-here63,is-cse-right-r64-here64,is-cse-right-r64-here65,is-cse-right-r64-away64,is-cse-right-r64-spill64,is-cse-left-r64-here64,is-plain-right-r64-here64,is-cse-right-r63-here64,is-cse-right-r65-here64' 1
Invoke-ReachBatch sweep '128,512,2048' '128,1024,4096' 'is-cse-right-r64-here63,is-cse-right-r64-here64' 1
Invoke-ReachBatch metadata '1024' '3072' 'is-cse-right-r2-here2,value-cse-right-r2-here2,has-cse-right-r2-here2,shown-cse-right-r2-here2,text-cse-right-r2-here2,read-cse-right-r2-here2,literal-cse-right-r2-here2,blank-cse-right-r2-here2' 1
Invoke-ReachBatch visible '1536' '1536' 'is-cse-right-r2,is-cse-right-r2-here2,is-cse-right-r10-here9,is-cse-right-r10-here10,is-cse-right-r512-here511,is-cse-right-r512-here512' 1
Invoke-ReachBatch pages '32' '1,32' 'read-array-x16384,read-array-x16384-spread16at256,read-array-x16384-spread64at256,read-array-x16384-spread256at256,read-array-x16384-spread512at256,read-array-x16384-pack512at256,read-array-x16384-spread512at257,read-cse-x16384-spread512at256,literal-array-x16384-spread512at256' 1
Invoke-ReachBatch boundary '32' '32' 'read-array-x16384-spread256at2,read-array-x16384-spread256at128,read-array-x16384-spread256at255,read-array-x16384-spread256at256,read-array-x16384-spread256at257,read-array-x16384-spread256at258,read-array-x16384-spread256at512,read-array-x16384-pack256at256' 1
Invoke-ReachBatch big4 '128' '256' 'read-array-right,read-array-left,literal-array-right,read-array-right-once,read-cse-right,is-array-right' 4
Invoke-ReachBatch tiles4 '64' '256' 'read-stack-right-r257,read-tile16-right-r257,read-tile128-right-r257,read-array-right-r257' 4
Invoke-ReachBatch heights4 '1024' '2048' 'read-cse-right-r2,read-cse-right-r2-here2,is-cse-right-r2,is-cse-right-r2-here2,is-cse-left-r2-here2,is-cse-right-r2-away2' 4
Invoke-ReachBatch cutoff4 '1536' '3072' 'is-cse-right-r64-here63,is-cse-right-r64-here64,is-cse-right-r64-here65,is-cse-right-r64-away64,is-cse-right-r64-spill64,is-plain-right-r64-here64' 4
Invoke-ReachBatch pages4 '32' '32' 'read-array-x16384,read-array-x16384-spread512at256,read-array-x16384-pack512at256,read-array-x16384-spread512at257' 4
```
