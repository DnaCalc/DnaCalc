# Counting three records depends on unrelated cells

[Generator](list-scan.ps1) · [Parameters](README.md#database-functions-and-the-last-used-row) · [All medians and ranges](list-scan-275ad9023.csv)

The same 2,048 formulas read a four-cell database. Put 4,095
unrelated numbers in consecutive rows on its sheet, then space
them 256 rows apart. A repeated edit took **30.44 and 359.08 ms**
in DNA and 1.86 and 1.68 ms in Excel. The database,
answers, formula count, used range and number of cells stayed fixed.

```excel
=ROW()+(DCOUNT(Ledger!$C$1:$C$4,,Ledger!$E$1:$E$2)-3)+$A$1
```

Ledger has a heading in C1 and a 1 in C2. C3 and C4 are empty.
E1 repeats the heading and E2 is empty. Because the field argument
is omitted, DCOUNT counts all three records. Gaps below C4 are
outside the list. A constant at IG1048576 on both Ledger and Spare
puts the last used row well below C4 even when the H cells move
between sheets.

All times are medians of three runs in milliseconds. A1 on Sheet1 changes
from 1 to 2, back to 1 and again to 2. Repeat is the last edit.
DNA used one worker except where marked (4). Compare growth within
each engine. Excel timings include COM.

## Separate the number of formulas from the number of extra cells

N formulas in B each use DCOUNT. M extra numbers occupy H starting
at row 65 in the packed case or rows 320, 576, 832 and so on in the
spaced case. Other sheet moves exactly those spaced cells to Spare.
Field 1 keeps the spaced layout on Ledger but counts just the numeric
record, subtracting 1 in place of 3.

| N | M | DNA spaced | DNA packed | DNA other sheet | DNA field 1 | Excel spaced | Excel packed | Excel other sheet | Excel field 1 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 32 | 1.17 | 1.09 | 0.98 | 1.21 | 1.65 | 1.29 | 1.26 | 1.36 |
| 64 | 512 | 1.74 | 1.20 | 1.03 | 1.00 | 1.83 | 1.26 | 1.38 | 1.23 |
| 64 | 2048 | 3.59 | 1.04 | 1.75 | 1.12 | 1.53 | 1.06 | 1.52 | 1.30 |
| 256 | 32 | 4.09 | 4.97 | 4.05 | 5.68 | 1.99 | 1.13 | 1.54 | 2.67 |
| 256 | 512 | 6.28 | 4.74 | 4.26 | 4.27 | 1.39 | 1.67 | 1.29 | 1.63 |
| 256 | 2048 | 14.15 | 4.77 | 3.95 | 3.85 | 1.54 | 1.67 | 3.46 | 1.88 |
| 1024 | 32 | 16.27 | 17.33 | 17.65 | 15.58 | 2.48 | 1.31 | 1.25 | 2.21 |
| 1024 | 512 | 25.04 | 16.48 | 17.17 | 17.40 | 1.42 | 1.53 | 1.41 | 1.88 |
| 1024 | 2048 | 70.59 | 19.06 | 14.90 | 31.30 | 2.18 | 1.82 | 2.07 | 1.85 |
| 2048 | 4095 | 359.08 | 30.44 | 30.37 | 28.70 | 1.68 | 1.86 | 3.67 | 2.47 |

At the largest size all four cases published 2,048 formulas per edit.
Dispatch took 0.78 and 0.93 ms
for packed and spaced H. Moving the spaced values to Spare cut the repeat to
30.37 ms. Specifying field 1 took
28.70 ms with the same spaced values still on Ledger.
The magnitude varied. The three spaced runs took
302.91–419.86 ms,
and the four-worker repeats ranged from
422.64 to
1134.91 ms.
The worker comparison is too noisy to infer a parallel slowdown.

## Change spacing alone

Hold N at 1,024 and M at 2,048. H starts at row 64 plus the spacing.
The middle column counts distinct [256-row storage pages](../../crates/calc-doc-model/src/cells.rs#L18)
occupied by H, excluding any additional pages used by the list or
the fixed marker. After 256, the row span continues to grow but
no more H pages are needed.

| Row spacing | Pages with H inputs | DNA repeat | Excel repeat |
| ---: | ---: | ---: | ---: |
| 1 | 9 | 19.06 | 1.82 |
| 2 | 17 | 15.38 | 1.63 |
| 8 | 65 | 15.88 | 1.69 |
| 32 | 257 | 20.30 | 1.41 |
| 64 | 513 | 25.34 | 2.77 |
| 128 | 1025 | 34.60 | 3.04 |
| 192 | 1537 | 47.57 | 1.39 |
| 255 | 2040 | 61.53 | 1.48 |
| 256 | 2048 | 70.59 | 2.18 |
| 257 | 2048 | 65.03 | 1.44 |
| 384 | 2048 | 76.93 | 3.40 |
| 511 | 2048 | 79.25 | 2.21 |

## Which formulas trigger the extra work?

Keep the spaced cells. `short` ends the list at C2, `one` adds one blank
record, and `filled` fills both blank records. `match` rejects blanks
with a numeric criterion. `all` uses DCOUNTA without a field.
`sum` uses DSUM with field 1. `rule` uses DSUM with a computed
criterion, `=C2>0`, under a blank heading.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `list-rows-step256` | 1024 | 2048 | 59.89 | 1.51 | 70.59 | 81.22 | 2.18 |
| `list-field-step256` | 1024 | 2048 | 22.96 | 1.64 | 31.30 | 16.57 | 1.85 |
| `list-short-step256` | 1024 | 2048 | 17.52 | 1.26 | 15.58 | – | 2.20 |
| `list-one-step256` | 1024 | 2048 | 68.85 | 1.24 | 65.76 | – | 1.17 |
| `list-filled-step256` | 1024 | 2048 | 17.11 | 1.87 | 16.13 | – | 1.73 |
| `list-match-step256` | 1024 | 2048 | 16.00 | 3.03 | 15.82 | – | 1.59 |
| `list-all-step256` | 1024 | 2048 | 62.51 | 2.71 | 65.67 | – | 1.68 |
| `list-sum-step256` | 1024 | 2048 | 17.18 | 1.39 | 17.26 | – | 1.31 |
| `list-rule-step256` | 1024 | 2048 | 133.89 | 2.50 | 118.83 | – | 3.31 |
| `list-rule-down` | 1024 | 2048 | 36.45 | 2.48 | 36.66 | – | 3.21 |

One trailing blank was enough. Extending the list by one cell from
C2 to C3 raised the repeated edit from
15.58 to 65.76 ms
in DNA. Filling the blanks or rejecting them via the criterion brought
it back to 16.13 and 15.82 ms respectively.
A computed criterion also made DSUM sensitive to the spacing.

Switch the field argument in the same file. At A1 = 1, `switch`
counts all three rows and `reverse` counts the one number. At A1 = 2
they exchange roles. Both branches must produce the same corrected
answer. N = 1,024 and M = 2,048.

| Case | DNA to 2 | DNA back to 1 | DNA to 2 again | Excel to 2 | Excel back to 1 | Excel to 2 again |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `list-switch-step256` | 16.49 | 67.86 | 15.27 | 3.43 | 2.55 | 2.10 |
| `list-reverse-step256` | 70.70 | 16.84 | 74.07 | 3.61 | 2.29 | 2.63 |
| `list-switch-down` | 21.52 | 22.12 | 20.85 | 3.09 | 1.84 | 1.44 |
| `list-reverse-down` | 18.16 | 21.43 | 20.07 | 2.97 | 2.86 | 1.42 |

## One spill and many calls

`map` places DCOUNT inside the lambda. `once` adds a single DCOUNT
difference to SEQUENCE. Both have one spill anchor. Comparing those
with ordinary formulas separates the number of calls from the number
of published formulas.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `list-map-step256` | 1024 | 2048 | 75.74 | 3.05 | 59.60 | – | 2.52 |
| `list-once-step256` | 1024 | 2048 | 2.00 | 1.47 | 2.04 | – | 1.59 |
| `list-map-down` | 1024 | 2048 | 9.66 | 2.88 | 11.30 | – | 3.28 |
| `list-once-down` | 1024 | 2048 | 2.09 | 1.27 | 2.80 | – | 1.68 |
| `list-map-step256-away` | 1024 | 2048 | 9.51 | 2.43 | 8.87 | – | 2.36 |
| `list-rows-step256` | 2048 | 4095 | 371.99 | 1.67 | 359.08 | 778.58 | 1.68 |
| `list-field-step256` | 2048 | 4095 | 28.93 | 1.68 | 28.70 | 36.89 | 2.47 |
| `list-rows-down` | 2048 | 4095 | 28.95 | 1.42 | 30.44 | 35.44 | 1.86 |
| `list-rows-step256-away` | 2048 | 4095 | 31.66 | 2.06 | 30.37 | 36.01 | 3.67 |
| `list-map-step256` | 2048 | 4095 | 214.33 | 4.46 | 193.38 | 259.60 | 4.25 |
| `list-once-step256` | 2048 | 4095 | 2.98 | 1.39 | 3.21 | 3.44 | 1.40 |

## Spread across columns instead

Each row holds 16 numbers in adjacent columns A through P (`pack16`)
or in columns A, Q, AG and so on (`tile16`). Their row addresses
are identical. Each group of 16 goes from one page to 16. The
corresponding four-column cases use four numbers per row instead.

| Case | N | M | DNA full | Excel full | DNA repeat | DNA repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `list-rows-tile16` | 512 | 8192 | 73.57 | 1.43 | 62.37 | 94.26 | 1.61 |
| `list-rows-pack16` | 512 | 8192 | 13.22 | 1.30 | 12.70 | 14.06 | 1.34 |
| `list-rows-tile4` | 512 | 8192 | 82.24 | 1.20 | 83.85 | – | 1.31 |
| `list-rows-pack4` | 512 | 8192 | 43.01 | 1.33 | 42.10 | – | 2.13 |
| `list-field-tile16` | 512 | 8192 | 7.09 | 1.32 | 7.00 | 11.04 | 1.36 |
| `list-rows-tile16-away` | 512 | 8192 | 9.05 | 1.56 | 10.48 | 8.28 | 1.79 |
| `list-rows-tile16` | 2048 | 4095 | 120.73 | 1.72 | 128.33 | – | 1.89 |
| `list-rows-pack16` | 2048 | 4095 | 37.53 | 1.71 | 41.13 | – | 1.67 |

## Source path

When the last blank record qualifies and no field is specified,
[the count](../../crates/calc-func/src/catalogue/database.rs#L635)
asks [how many blank rows remain](../../crates/calc-func/src/catalogue/database.rs#L464).
[Computed criteria](../../crates/calc-func/src/catalogue/database.rs#L259)
also need the [list extent](../../crates/calc-func/src/catalogue/database.rs#L217).
Both paths request the last used row **before** limiting it to the end
of the list. The [host](../../crates/calc-engine/src/read.rs#L3459)
walks the sheet's pages for that request. One such walk per evaluation
would visit a number of pages proportional to calls × occupied pages.
The timings cover recalculation. We did not instrument page visits.


## Verification and reproduction

Windows, native optimized perf build from `275ad9023`,
SHA-256 `B994F2DFA69776663AB9D69716837E674113658F39DA7BFC3FCC58FB1716302F`. The 306 paired trials cover
102 configurations. Four-worker replays added 42 DNA runs.
Regenerated workbook parts matched. Both engines returned the exact
row number plus A1 on full calculation and on all three changes.
Excel checked the cell after the outputs was empty. DNA verified
the saved results on reopening and after recalculation. Publication
counts matched every B formula on every edit. Only the computed
criterion adds a helper on full calculation.

* DNA ran in a fresh process for each sample. First calculation
  excludes import. Edits include dispatch, evaluation and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. A guarded
  private session used the same files. Timings include COM. Opening
  can include calculation and file access. A warm-up CalculateFull
  preceded the timed full calculation. Edits used automatic calculation.
* Generation and checks ran outside calculation timers. Navigation
  and Excel memory were not measured. DNA peak private memory reached
  18.0 MiB including checks and save. The CSV uses microseconds
  and bytes and includes ranges for each calculation and edit.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate private Excel session per paired batch.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-ListScanBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -LineScan -Readers $N -Inputs $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/list-scan-$Id"
}
Invoke-ListScanBatch grid '64,256,1024' '32,512,2048' 'list-rows-step256,list-field-step256,list-rows-down,list-rows-step256-away' 1
Invoke-ListScanBatch spacing '1024' '2048' 'list-rows-step2,list-rows-step8,list-rows-step32,list-rows-step64,list-rows-step128,list-rows-step192,list-rows-step255,list-rows-step257,list-rows-step384,list-rows-step511' 1
Invoke-ListScanBatch options '1024' '32,2048' 'list-short-step256,list-one-step256,list-filled-step256,list-match-step256,list-all-step256,list-sum-step256,list-rule-step256,list-rule-down' 1
Invoke-ListScanBatch switch '1024' '2048' 'list-switch-step256,list-reverse-step256,list-switch-down,list-reverse-down' 1
Invoke-ListScanBatch spill '1024' '32,2048' 'list-map-step256,list-once-step256,list-map-down,list-once-down,list-map-step256-away' 1
Invoke-ListScanBatch columns '512' '256,2048,8192' 'list-rows-tile16,list-rows-pack16,list-rows-tile4,list-rows-pack4,list-field-tile16,list-rows-tile16-away' 1
Invoke-ListScanBatch high '2048' '4095' 'list-rows-step256,list-field-step256,list-rows-down,list-rows-step256-away,list-map-step256,list-once-step256,list-rows-tile16,list-rows-pack16' 1
Invoke-ListScanBatch grid4 '1024' '2048' 'list-rows-step256,list-field-step256,list-rows-down,list-rows-step256-away' 4
Invoke-ListScanBatch columns4 '512' '8192' 'list-rows-tile16,list-rows-pack16,list-field-tile16,list-rows-tile16-away' 4
Invoke-ListScanBatch high4 '2048' '4095' 'list-rows-step256,list-field-step256,list-rows-down,list-rows-step256-away,list-map-step256,list-once-step256' 4
```
