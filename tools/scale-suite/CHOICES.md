# When a one-cell selector makes an unused branch expensive

[Generator](choices.ps1) · [Parameters](README.md#choosing-among-alternatives) · [Medians and ranges](choices-a419f79f4.csv)

## One omitted column number

Adding `,1` to INDEX reduced the median repeat edit from
**47.50 to 0.15 ms** in DNA.
Excel took 5.63 and 3.62 ms.
Both selectors produce 1. Both spills contain just 16 numbers and
always choose the first alternative.

Set A1 to 1 and enter either formula in B1. Change A1 to 2, back
to 1 and again to 2. B1:B16 must always equal row number plus A1.

```excel
=SEQUENCE(16)+SUM(CHOOSE(INDEX(SEQUENCE(2),1),1,SUM(SEQUENCE(131072))-8590000128+2))-1+$A$1
=SEQUENCE(16)+SUM(CHOOSE(INDEX(SEQUENCE(2),1,1),1,SUM(SEQUENCE(131072))-8590000128+2))-1+$A$1
```

The unused branch sums K integers and subtracts the known sum before
adding 2. If it were selected, every result would be off by one.
Holding the outputs fixed, only the omitted-column case shows strong
growth in DNA time and memory as K increases. At K = 131,072, DNA
full calculation took 44.37 and 0.28 ms.
The slowest explicit-column repeat was 0.18 ms and
the fastest omitted-column repeat was 41.72 ms.

Times below are median milliseconds over three trials. Repeat refers to
the last edit. MiB is the median process peak private memory through
first calculation, including import. DNA used one worker unless marked
otherwise. Excel reported 16 threads. Its times include COM overhead.
Short Excel timings varied considerably. Compare the
ranges in the CSV before interpreting small differences.

| K terms | DNA row | DNA point | Excel row | Excel point | DNA row MiB | DNA point MiB |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 128 | 0.23 | 0.10 | 3.17 | 1.65 | 2.23 | 2.24 |
| 2,048 | 1.06 | 0.27 | 1.95 | 2.01 | 2.52 | 2.25 |
| 8,192 | 2.98 | 0.13 | 3.75 | 2.12 | 3.00 | 2.25 |
| 65,536 | 26.09 | 0.28 | 4.35 | 1.93 | 9.79 | 2.30 |
| 131,072 | 47.50 | 0.15 | 5.63 | 3.62 | 15.84 | 2.30 |

## Which selectors trigger it?

With K = 65,536, changing a **vertical** two-item array to a **horizontal**
one in INDEX took the repeat from 26.09 to
0.43 ms in DNA. Both use just the row
argument. A direct reference was fast. Calculating the column first
brought the higher cost back.
With `wrapped`, SUM around the omitted-column INDEX reduced the time
to 0.36 ms. The [selector key](README.md#choosing-among-alternatives)
gives the exact expression for each row.

| Selector | CHOOSE DNA | CHOOSE Excel | IF DNA | IF Excel |
| --- | ---: | ---: | ---: | ---: |
| `value` | 0.47 | 1.80 | 0.42 | 4.82 |
| `cell` | 0.23 | 1.52 | 0.47 | 2.22 |
| `total` | 0.37 | 1.44 | 0.19 | 1.70 |
| `point` | 0.28 | 1.93 | 0.24 | 1.54 |
| `matrix` | 0.11 | 3.96 | 0.42 | 1.64 |
| `wrapped` | 0.36 | 1.50 | 0.37 | 1.49 |
| `horizontal` | 0.43 | 1.44 | 0.31 | 1.06 |
| `one` | 0.38 | 1.68 | 0.33 | 1.33 |
| `ref` | 0.23 | 1.50 | 0.16 | 2.60 |
| `row` | 26.09 | 4.35 | 23.88 | 5.13 |
| `zero` | 25.85 | 5.19 | 27.17 | 3.63 |
| `missing` | 24.92 | 4.68 | 29.41 | 3.66 |
| `col` | 26.47 | 5.09 | 26.89 | 4.21 |
| `computed` | 23.47 | 2.43 | 22.73 | 6.47 |
| `literal` | 24.47 | 9.14 | 24.85 | 3.57 |
| `p1` | 23.67 | 3.73 | 26.30 | 3.62 |
| `p2` | 25.76 | 3.46 | 24.83 | 2.75 |
| `p8` | 29.08 | 3.92 | 27.90 | 4.76 |

The same timing difference appears with IFERROR and IFNA. Each receives the
result of IF, which returns 1 on success and #N/A to request the
fallback. No error is needed in these probes. SWITCH was expensive
even with an explicit scalar. The four-worker replay checks the
same CHOOSE and IF cases.

N counts output rows and M counts alternatives. Published counts
DNA formula anchors on the repeat edit. A dash means no replay.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `choose-row-sum65536` | 16 | 2 | 1 | 27.60 | 3.52 | 26.09 | 25.14 | 4.35 |
| `choose-point-sum65536` | 16 | 2 | 1 | 0.49 | 1.29 | 0.28 | 0.45 | 1.93 |
| `if-row-sum65536` | 16 | 2 | 1 | 23.41 | 3.52 | 23.88 | 24.61 | 5.13 |
| `if-point-sum65536` | 16 | 2 | 1 | 0.44 | 1.98 | 0.24 | 0.47 | 1.54 |
| `iferror-row-sum65536` | 16 | 2 | 1 | 21.63 | 4.09 | 21.68 | – | 4.18 |
| `iferror-point-sum65536` | 16 | 2 | 1 | 0.28 | 1.51 | 0.13 | – | 2.63 |
| `ifna-row-sum65536` | 16 | 2 | 1 | 21.97 | 2.92 | 22.33 | – | 3.58 |
| `ifna-point-sum65536` | 16 | 2 | 1 | 0.25 | 3.21 | 0.11 | – | 2.63 |
| `switch-row-sum65536` | 16 | 2 | 1 | 22.23 | 3.73 | 22.46 | – | 3.23 |
| `switch-point-sum65536` | 16 | 2 | 1 | 22.25 | 4.65 | 23.17 | – | 3.11 |

### Switching the costly branch on and off

One workbook also alternates between using and ignoring the sum.
With a scalar selector the repeat edit chose the sum and took
32.31 ms. Restoring A1 = 1 chose the constant and took 0.62 ms.
With a 64-element selector the same edits took
29.19 and 29.60 ms.
Excel took 4.84 and 1.78 ms for the scalar, and 4.32 and 4.49 ms
for the array.
All 64 output cells changed on every edit.

## Selecting a whole spill

Every alternative here produces SEQUENCE(N). `edge` gives CHOOSE
an N-row selector containing only ones or only M, switching with A1.
`scalar` does the same with a single number. `inline` writes SEQUENCE
in each alternative and `shared` binds it once with LET.

With N = 8,192 and M = 128, the inline array selector took
**254.89 ms** and reached **54.4 MiB**.
Keeping the selector and sharing the sequence took
43.63 ms and 6.2 MiB.
Keeping the inline expressions and using one selector took
9.93 ms and 6.1 MiB.
In Excel the inline and shared repeat ranges overlapped. Their medians
were 69.59 and 72.49 ms.
The scalar selector with inline expressions took 6.68 ms.

All three produced one spill of the same size. The difference is
consistent with retaining many intermediate arrays. The probes do
not count allocations.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `choose-edge-inline` | 2048 | 4 | 1 | 11.12 | 4.35 | 10.22 | – | 2.89 |
| `choose-edge-shared` | 2048 | 4 | 1 | 7.75 | 3.82 | 8.03 | – | 6.88 |
| `choose-edge-inline` | 2048 | 32 | 1 | 27.96 | 5.74 | 28.57 | – | 5.80 |
| `choose-edge-shared` | 2048 | 32 | 1 | 10.34 | 6.95 | 9.99 | – | 9.27 |
| `choose-edge-inline` | 2048 | 128 | 1 | 89.31 | 24.37 | 112.93 | – | 23.44 |
| `choose-edge-shared` | 2048 | 128 | 1 | 13.67 | 18.42 | 13.92 | – | 18.68 |
| `choose-edge-inline` | 8192 | 128 | 1 | 303.12 | 69.17 | 254.89 | 257.70 | 69.59 |
| `choose-edge-shared` | 8192 | 128 | 1 | 47.08 | 82.28 | 43.63 | 37.37 | 72.49 |
| `choose-scalar-inline` | 8192 | 128 | 1 | 12.38 | 6.46 | 9.93 | 9.82 | 6.68 |
| `choose-scalar-shared` | 8192 | 128 | 1 | 10.80 | 3.49 | 10.04 | – | 9.27 |

## Numbered alternatives

At 4,096 positions, increasing the number of scalar alternatives
from 2 to 126 took the DNA repeat for a first match in SWITCH
from 25.37 to 88.86 ms. CHOOSE took
27.73 and 27.24 ms. The SWITCH comparison loop can
finish on its first match. Preparation for the other arguments is
worth investigating separately.

`first` and `last` select the same position for all rows.
`cycle` visits the positions in turn and shifts them by one on each
edit. The formula subtracts the expected position from the chosen
number, so selecting another number fails the check.

| Case | N | M | Published | DNA full (1) | Excel full | DNA repeat (1) | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `choose-first` | 4096 | 2 | 1 | 23.82 | 3.71 | 27.73 | – | 3.78 |
| `choose-last` | 4096 | 2 | 1 | 22.89 | 3.86 | 23.93 | – | 4.80 |
| `switch-first` | 4096 | 2 | 1 | 23.42 | 6.83 | 25.37 | – | 7.79 |
| `switch-last` | 4096 | 2 | 1 | 27.57 | 4.98 | 24.50 | – | 5.45 |
| `choose-first` | 4096 | 126 | 1 | 22.82 | 6.40 | 27.24 | 26.54 | 9.58 |
| `choose-last` | 4096 | 126 | 1 | 25.73 | 7.38 | 23.41 | 26.40 | 5.91 |
| `choose-cycle` | 4096 | 126 | 1 | 40.20 | 8.04 | 42.77 | 37.69 | 8.04 |
| `index-cycle` | 4096 | 126 | 1 | 57.56 | 5.46 | 53.84 | 44.95 | 6.18 |
| `switch-first` | 4096 | 126 | 1 | 87.05 | 8.80 | 88.86 | 77.45 | 8.77 |
| `switch-last` | 4096 | 126 | 1 | 173.05 | 43.77 | 156.71 | 179.35 | 44.06 |
| `switch-cycle` | 4096 | 126 | 1 | 136.17 | 23.35 | 141.86 | 144.83 | 28.86 |
| `cells-cycle` | 512 | 126 | 512 | 11.88 | 4.06 | 12.01 | – | 3.19 |
| `map-cycle` | 512 | 126 | 1 | 8.56 | 2.57 | 7.38 | – | 4.55 |
| `choose-cycle` | 512 | 126 | 1 | 7.29 | 2.72 | 9.15 | – | 2.51 |

## Source pointers

* [INDEX](../../crates/calc-func/src/catalogue/lookup.rs#L2102) with an
  omitted column can return a whole row of a vertical array. Even when
  that row has one item, its array shape matters to a surrounding call.
  The one-row and reference cases have separate handling.
* When the selector is an array, [lazy_finish](../../crates/calc-fml/src/eval/run.rs#L3672)
  asks for all remaining arguments before
  [selecting each element](../../crates/calc-fml/src/eval/run.rs#L3795).
  The scalar [CHOOSE](../../crates/calc-func/src/catalogue/lookup.rs#L2245)
  asks for the argument at the requested index.
  [SWITCH](../../crates/calc-func/src/catalogue/logical_more.rs#L241)
  compares cases in order.

These are observations on generated inputs. A different branch can
change the shape of an array result. The tests do not establish that
skipping every unselected expression would preserve Excel semantics.

## Verification and reproduction

The 756 paired trials covered 252 batch settings and
250 distinct shape and size combinations. Four-worker replays added
72 DNA trials. All regenerated fixture hashes matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. Excel checked the cell after the
results was blank. DNA checked the saved values on reopening and after
recalculation. First and full publication counts matched the formula
anchor counts. No navigation was timed.

* Windows checkout `a419f79f4` used the optimized native perf build
  from `468eeaaf3`.
  Engine and harness sources matched.
  SHA-256 `6D6D116D4FB933F08729B0A9DAB00666C60AA57242E7AB0EB27AFB531158824B`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 59.8 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for the paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-ChoicesBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Choices -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/choices-$Id"
}
Invoke-ChoicesBatch grid '64,512,4096' '2,16,126' 'choose-first,choose-last,choose-cycle,choose-scalar,index-cycle,switch-first,switch-last,switch-cycle' 1
Invoke-ChoicesBatch width '4096' '32,64,128,254' 'choose-first,choose-edge,choose-scalar,choose-cycle,index-cycle' 1
Invoke-ChoicesBatch arrays '128,2048' '4,32,128' 'choose-edge-inline,choose-edge-shared,choose-scalar-inline,choose-scalar-shared' 1
Invoke-ChoicesBatch large '8192' '128' 'choose-edge-inline,choose-edge-shared,choose-scalar-inline,choose-scalar-shared,choose-edge,choose-scalar' 1
Invoke-ChoicesBatch scalar '64,512' '4,126' 'cells-cycle,map-cycle,choose-cycle,cells-edge,map-edge,choose-edge' 1
Invoke-ChoicesBatch cost '64' '2' 'choose-first-sum65536,choose-skip-sum65536,choose-last-sum65536,choose-edge-sum65536,choose-scalar-sum65536,if-first-sum65536,if-skip-sum65536,if-last-sum65536,if-scalar-sum65536,if-edge-sum65536,iferror-first-sum65536,iferror-skip-sum65536,iferror-last-sum65536,ifna-first-sum65536,ifna-skip-sum65536,switch-first-sum65536,switch-skip-sum65536' 1
Invoke-ChoicesBatch terms '8,2048' '2' 'choose-first-sum1024,choose-first-sum8192,choose-first-sum131072,choose-skip-sum131072,if-first-sum1024,if-first-sum8192,if-first-sum131072,if-skip-sum131072' 1
Invoke-ChoicesBatch masks '16' '2' 'choose-value-sum65536,choose-cell-sum65536,choose-total-sum65536,choose-row-sum65536,choose-point-sum65536,choose-matrix-sum65536,choose-zero-sum65536,choose-missing-sum65536,choose-col-sum65536,choose-wrapped-sum65536,choose-literal-sum65536,choose-p1-sum65536,choose-p2-sum65536,choose-p8-sum65536,if-value-sum65536,if-cell-sum65536,if-total-sum65536,if-row-sum65536,if-point-sum65536,if-matrix-sum65536,if-zero-sum65536,if-missing-sum65536,if-col-sum65536,if-wrapped-sum65536,if-literal-sum65536,if-p1-sum65536,if-p2-sum65536,if-p8-sum65536' 1
Invoke-ChoicesBatch axis '16' '2' 'choose-horizontal-sum65536,choose-one-sum65536,choose-ref-sum65536,choose-computed-sum65536,if-horizontal-sum65536,if-one-sum65536,if-ref-sum65536,if-computed-sum65536' 1
Invoke-ChoicesBatch fallback '16' '2' 'iferror-value-sum65536,iferror-row-sum65536,iferror-point-sum65536,iferror-zero-sum65536,iferror-wrapped-sum65536,iferror-literal-sum65536,iferror-p1-sum65536,ifna-value-sum65536,ifna-row-sum65536,ifna-point-sum65536,ifna-zero-sum65536,ifna-wrapped-sum65536,ifna-literal-sum65536,ifna-p1-sum65536,switch-value-sum65536,switch-row-sum65536,switch-point-sum65536,switch-zero-sum65536,switch-wrapped-sum65536,switch-literal-sum65536,switch-p1-sum65536' 1
Invoke-ChoicesBatch growth '16' '2' 'choose-row-sum128,choose-point-sum128,if-row-sum128,if-point-sum128,choose-row-sum2048,choose-point-sum2048,if-row-sum2048,if-point-sum2048,choose-row-sum8192,choose-point-sum8192,if-row-sum8192,if-point-sum8192,choose-row-sum131072,choose-point-sum131072,if-row-sum131072,if-point-sum131072' 1
Invoke-ChoicesBatch grid4 '4096' '126' 'choose-first,choose-last,choose-cycle,choose-scalar,index-cycle,switch-first,switch-last,switch-cycle' 4
Invoke-ChoicesBatch large4 '8192' '128' 'choose-edge-inline,choose-edge-shared,choose-scalar-inline,choose-edge' 4
Invoke-ChoicesBatch cost4 '64' '2' 'choose-first-sum65536,choose-skip-sum65536,if-first-sum65536,if-skip-sum65536' 4
Invoke-ChoicesBatch masks4 '16' '2' 'choose-row-sum65536,choose-point-sum65536,choose-zero-sum65536,choose-p1-sum65536,if-row-sum65536,if-point-sum65536,if-zero-sum65536,if-p1-sum65536' 4
```
