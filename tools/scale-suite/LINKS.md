# Discovering one dependency late in an upward chain

[Generator](links.ps1) · [Parameters](README.md#discovering-a-link-in-a-chain) · [Timings and ranges](links-fd02ae29d.csv)

Changing **C4096 to B4096 in an IF branch that never runs** took a
repeat edit from **486.06 to 8.50 ms** in DNA with one worker.
Excel took 3.97 and 2.99 ms.
Only one formula differed. Both versions use INDIRECT to read B4096
on the timed edit. All 4,096 formulas changed their results.
With four requested workers the same comparison took 10.87 and
10.42 ms. The [1,024-formula boundary](#adding-an-independent-formula-changes-the-scheduling-cost)
helps explain the difference.

## Reproduce the one-letter change

Set A1 to 1. In B4096 enter `=ROW()+$A$1`. In B4095 use one of these
formulas. In B1 enter `=B2-1` and fill down through B4094.

```excel
=IF($A$1=3,C4096,IF($A$1=1,4096+$A$1,INDIRECT("B4096")))-1
=IF($A$1=3,B4096,IF($A$1=1,4096+$A$1,INDIRECT("B4096")))-1
```

Change A1 to 2, restore 1, then change it to 2 again. Each B cell
should show its row number plus A1. At 1 the formula computes the
number itself. At 2 it reads the next row by address. Only the second
version gives the engine a direct reference to that row in advance.
The chain never has a circular dependency.

Tables give medians of three trials in milliseconds. Case names omit
the common `link-` prefix. D counts formulas in each chain including
the source. `one1` changes only the link next to the source.
Unless labeled otherwise DNA used one worker. Parentheses give the
requested count. A dash means that setting was not replayed.
Repeat is the final change to 2.

| Case | D | Chains | Formulas | DNA full | Edit | Restore | Repeat | Repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `marked-up-one1` | 512 | 1 | 512 | 1.35 | 1.74 | 1.35 | 1.28 | 1.88 | 2.14 |
| `marked-up-one1` | 2048 | 1 | 2048 | 4.15 | 5.08 | 4.61 | 4.50 | 4.98 | 2.10 |
| `marked-up-one1` | 4096 | 1 | 4096 | 7.77 | 8.83 | 8.29 | 8.50 | 10.42 | 2.99 |
| `beside-up-one1` | 512 | 1 | 512 | 1.16 | 8.40 | 1.48 | 8.85 | 10.62 | 1.91 |
| `beside-up-one1` | 2048 | 1 | 2048 | 4.44 | 79.11 | 5.10 | 80.36 | 5.47 | 2.42 |
| `beside-up-one1` | 4096 | 1 | 4096 | 8.94 | 408.23 | 12.90 | 486.06 | 10.87 | 3.97 |

The three repeats at D = 4,096 took 355.08–607.67
ms for C and 6.96–9.77 ms for B. Dispatch
medians were 1.61 and 0.40 ms.
The large difference arose after dispatch.

## A dormant read becomes active

Remove the outer IF to get `wake`. Replace INDIRECT with a direct
reference to get `skip`. The `down` variant starts at B1 and
propagates toward larger row numbers.

| Case | D | Chains | Formulas | DNA full | Edit | Restore | Repeat | Repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wake-up-one1` | 256 | 1 | 256 | 0.88 | 3.94 | 0.93 | 3.84 | – | 1.75 |
| `wake-up-one1` | 512 | 1 | 512 | 0.95 | 8.06 | 1.49 | 7.81 | 9.05 | 2.29 |
| `wake-up-one1` | 1024 | 1 | 1024 | 2.66 | 24.87 | 2.29 | 23.14 | 2.73 | 4.92 |
| `wake-up-one1` | 2048 | 1 | 2048 | 4.16 | 79.01 | 5.28 | 79.80 | 6.23 | 2.16 |
| `wake-up-one1` | 4096 | 1 | 4096 | 7.17 | 317.17 | 9.90 | 340.08 | 10.17 | 3.48 |
| `skip-up-one1` | 4096 | 1 | 4096 | 6.65 | 7.52 | 6.29 | 6.03 | 6.45 | 3.58 |
| `wake-down-one1` | 4096 | 1 | 4096 | 8.94 | 9.82 | 10.62 | 10.00 | 10.22 | 3.66 |

Doubling depth from 2,048 to 4,096 multiplied the upward repeat by
4.26×.
The direct control changed by 1.72×.
This looks like roughly quadratic work on the larger upward chains.
Neither the full calculation with A1 at 1 nor the restore requires
the hidden dependency.

| Case | D | Chains | Formulas | DNA full | Edit | Restore | Repeat | Repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wake-up-one1` | 2048 | 1 | 2048 | 10.28 | 152.25 | 14.26 | 163.17 | 5.62 | 2.05 |
| `sleep-up-one1` | 2048 | 1 | 2048 | 9.81 | 8.95 | 141.44 | 8.87 | 5.32 | 1.69 |
| `route-up-one1` | 2048 | 1 | 2048 | 8.27 | 150.54 | 14.99 | 165.74 | 4.65 | 2.39 |
| `switch-up-one1` | 2048 | 1 | 2048 | 6.72 | 137.54 | 12.70 | 164.22 | 5.08 | 2.29 |
| `skip-up-one1` | 2048 | 1 | 2048 | 5.98 | 6.60 | 6.80 | 7.06 | 3.38 | 2.70 |
| `wake-down-one1` | 2048 | 1 | 2048 | 8.70 | 9.84 | 9.06 | 11.06 | – | 2.30 |
| `wake-up-last1` | 2048 | 1 | 2048 | 8.14 | 10.06 | 13.26 | 11.53 | – | 2.69 |

* `sleep` swaps the IF arms. The expensive operation moves to restore.
* `route` chooses between A1 and the preceding formula by passing an
  IF result to INDIRECT. `switch` uses OFFSET for the same choice.
  Both adjust the A1 value to keep the checked numbers identical.
* `last1` moves the hidden read to the opposite end of the chain.
  Now there are no other links waiting for its result.

## Adding an independent formula changes the scheduling cost

| Case | D | Chains | Formulas | Repeat (1) | Repeat (2) | Repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wake-up-one1` | 1023 | 1 | 1023 | 24.24 | 26.36 | 30.21 | 4.90 |
| `wake-up-one1` | 1024 | 1 | 1024 | 30.16 | 2.60 | 2.71 | 3.47 |
| `wake-up-one1` | 1025 | 1 | 1025 | 24.34 | 3.11 | 2.56 | 2.93 |
| `skip-up-one1` | 1023 | 1 | 1023 | 1.83 | – | 1.92 | 2.19 |
| `skip-up-one1` | 1024 | 1 | 1024 | 1.71 | – | 1.58 | 2.30 |
| `skip-up-one1` | 1025 | 1 | 1025 | 2.87 | – | 1.68 | 2.48 |
| `wake-up-one1` | 511 | 2 | 1022 | 17.62 | – | 19.54 | 1.93 |
| `wake-up-one1` | 512 | 2 | 1024 | 22.37 | – | 3.65 | 2.54 |
| `wake-up-one1` | 513 | 2 | 1026 | 20.74 | – | 3.72 | 2.04 |
| `wake-up-stride-one1` | 511 | 2 | 1022 | 19.43 | – | 18.81 | 1.96 |
| `wake-up-stride-one1` | 512 | 2 | 1024 | 18.75 | – | 3.33 | 1.65 |
| `wake-up-stride-one1` | 513 | 2 | 1026 | 22.44 | – | 2.75 | 2.04 |

With two or four workers the drop comes at **1,024 formulas**.
It also appears with two chains of 512, whether arranged together or
interleaved. At one worker it does not appear.

| Case | D | Chains | Formulas | Repeat (1) | Repeat (2) | Repeat (4) | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wake-up-one1` | 1023 | 1 | 1023 | 38.27 | 50.17 | 87.56 | 2.43 |
| `wake-up-one1-pad1` | 1023 | 1 | 1024 | 70.22 | 6.10 | 4.62 | 1.99 |
| `wake-up-one1-pad2` | 1023 | 1 | 1025 | 53.63 | 6.36 | 3.74 | 2.93 |
| `skip-up-one1` | 1023 | 1 | 1023 | 3.80 | – | 3.60 | 2.52 |
| `skip-up-one1-pad1` | 1023 | 1 | 1024 | 3.81 | – | 3.75 | 1.95 |
| `wake-up-one1-pad14` | 1008 | 1 | 1022 | 62.11 | – | 65.57 | 2.55 |
| `wake-up-one1-pad15` | 1008 | 1 | 1023 | 46.68 | – | 31.88 | 2.00 |
| `wake-up-one1-pad16` | 1008 | 1 | 1024 | 49.65 | – | 5.39 | 2.22 |
| `wake-up-one1-pad17` | 1008 | 1 | 1025 | 52.42 | – | 7.19 | 1.88 |

Hold every formula in the 1,023-row chain fixed. Add only
`=ROW()+$A$1` in B1024. It does not read the chain or feed any of its
formulas. Four-worker repeats went from
31.43–89.76 to
3.19–6.80 ms across the three trials.
Timings varied considerably in this batch, but the ranges did not
overlap. The drop recurred when adding the sixteenth independent
reader beside a chain of length 1,008.

## The first calculation alone can be slow

An ordinary `indirect` link always uses INDIRECT, so after its first
calculation DNA already knows the dependency. The warm full calculation
and subsequent edits are much cheaper. The following tables distinguish
DNA's first calculation after import from Excel's open, which may include
both disk access and calculation. There is no directly comparable
Excel first-calculation timer here.

| Case | D | Chains | Formulas | First (1) | First (4) | Full (1) | Repeat (1) | Excel open | Excel full |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `indirect-up-one1` | 128 | 1 | 128 | 2.78 | – | 0.51 | 0.38 | 311.43 | 3.64 |
| `indirect-up-one1` | 256 | 1 | 256 | 5.76 | – | 0.85 | 0.66 | 253.97 | 6.14 |
| `indirect-up-one1` | 512 | 1 | 512 | 10.62 | – | 1.82 | 1.22 | 316.95 | 3.79 |
| `indirect-up-one1` | 1024 | 1 | 1024 | 30.70 | 7.51 | 3.41 | 3.21 | 308.99 | 3.54 |
| `indirect-up-one1` | 2048 | 1 | 2048 | 95.26 | 12.56 | 7.74 | 5.29 | 286.36 | 2.44 |
| `indirect-up-one1` | 4096 | 1 | 4096 | 381.64 | 21.11 | 11.41 | 11.29 | 278.35 | 2.23 |
| `indirect-down-one1` | 4096 | 1 | 4096 | 22.14 | 19.85 | 10.83 | 8.73 | 340.76 | 3.33 |
| `indirect-up-last1` | 4096 | 1 | 4096 | 24.75 | 24.66 | 10.31 | 7.65 | 286.60 | 2.20 |
| `direct-up` | 4096 | 1 | 4096 | 33.99 | 24.90 | 13.43 | 14.68 | 330.00 | 2.31 |
| `indirect-up-one1` | 8192 | 1 | 8192 | 2098.38 | 33.28 | 28.70 | 26.02 | 398.53 | 4.53 |
| `indirect-up-last1` | 8192 | 1 | 8192 | 35.94 | 36.62 | 20.36 | 18.66 | 396.54 | 4.77 |
| `hint-up-one1` | 8192 | 1 | 8192 | 35.83 | 38.10 | 19.91 | 19.38 | 471.83 | 5.86 |
| `decoy-up-one1` | 8192 | 1 | 8192 | 2581.28 | 38.94 | 40.85 | 33.99 | 436.67 | 7.71 |

In the 8,192-formula chain the first calculation took
1990.61–2240.71 ms. The full recalculation
took 19.48–45.66 ms. The `hint` and
`decoy` pair again differ only in whether an unselected reference points
to the real dependency in B or an empty cell in C.

| Case | D | Chains | Formulas | First (1) | First (4) | Full (1) | Repeat (1) | Excel open | Excel full |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `indirect-up-one1` | 2048 | 1 | 2048 | 80.50 | – | 4.40 | 3.68 | 191.02 | 1.46 |
| `indirect-up-one2` | 2048 | 1 | 2048 | 83.74 | – | 4.63 | 4.08 | 191.59 | 1.81 |
| `indirect-up-one16` | 2048 | 1 | 2048 | 81.38 | – | 4.78 | 3.91 | 260.12 | 3.50 |
| `indirect-up-one256` | 2048 | 1 | 2048 | 73.14 | – | 4.44 | 3.84 | 253.80 | 1.64 |
| `indirect-up-one512` | 2048 | 1 | 2048 | 55.53 | – | 4.49 | 4.51 | 181.82 | 2.49 |
| `indirect-up-one1024` | 2048 | 1 | 2048 | 33.26 | – | 4.68 | 3.70 | 257.99 | 2.14 |
| `indirect-up-one1536` | 2048 | 1 | 2048 | 16.49 | – | 5.18 | 3.83 | 213.98 | 1.79 |
| `indirect-up-one2047` | 2048 | 1 | 2048 | 10.55 | – | 4.80 | 3.73 | 198.62 | 1.64 |
| `offset-up-one1` | 4096 | 1 | 4096 | 352.40 | 22.79 | 9.95 | 8.24 | 323.70 | 3.16 |
| `anchor-up-one1` | 4096 | 1 | 4096 | 17.82 | 21.75 | 8.88 | 9.44 | 327.34 | 5.27 |

The nearer the hidden link is to the source at the bottom, the
more formulas depend on its result. Moving it toward the top
reduces the initial cost. OFFSET from A1 hides the target, while
OFFSET from the target itself makes it explicit. The CSV also covers
multiple hidden links, separate chain counts, chains that reverse
direction, and INDIRECT with an address computed by ADDRESS.

## Source leads

When a formula waits on another formula, [the cycle check](../../crates/calc-engine/src/recalc.rs#L8122)
follows successive waits to see whether they lead back to that
formula. If the bottom link has to wait and each subsequent reader
waits on the preceding one, the path examined could grow by one on
each step. This would fit both the depth and position measurements.
These timings do not count actual visits.

[The default minimum](../../crates/calc-engine/src/state.rs#L616) for
[the parallel route](../../crates/calc-engine/src/recalc.rs#L3279)
is 1,024 formulas. That route [orders formulas by level](../../crates/calc-engine/src/recalc.rs#L3226)
and may process a narrow level on a single thread. A change in
scheduling can matter even when the chain offers little opportunity
to do arithmetic concurrently.


## Verification and reproduction

The 462 paired trials covered 154 batch settings and
135 distinct shape and size combinations. Two- and four-worker replays added
246 DNA trials. All regenerated workbook parts matched. Both engines
returned the exact sequence of row number plus A1 on full calculation
and after each of the three changes. Excel checked the cell after the
results was blank. DNA checked the saved values on reopening and after
recalculation. First and full publication counts matched the formula
anchor counts. No navigation was timed.

* Windows checkout `fd02ae29d` used the optimized native perf build
  from `02175f352`.
  Engine and harness sources matched. A separate change to the desktop title bar does not enter these headless trials.
  SHA-256 `83C8533657DBD8A441695B1CFA3CA30FC2BBC0EBC9986437D499EB8F508B1A48`. A fresh process ran each DNA trial.
  First calculation excludes import. Edits include dispatch, calculation
  and publication.
* Excel 16.0 build 20729 reported 16 calculation threads. Timings include
  COM calls. Open can include calculation and file access. A warm-up
  CalculateFull preceded the timed full calculation.
* Generation and result checks were outside the calculation timers.
  The CSV uses microseconds and bytes, including ranges for calculation
  and edit times. DNA process peak private memory reached 50.3 MiB
  including checks and save. Excel memory was not measured.

Run from the repository root in PowerShell 7 with fresh output directories.
After defining the function each batch can run independently. These commands
start a separate guarded private Excel session per paired batch. The
capture used one guarded private session for the paired batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-LinkBatch($Id,$N,$M,$Shapes,$Workers=1){
    $pair=$Workers -eq 1
    ./tools/scale-suite/run.ps1 -Branches -Depth $N -Chains $M -Shapes $Shapes `
        -Threads $Workers -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel:$pair -Out "target/links-$Id"
}
Invoke-LinkBatch grid '128,256,512,1024,2048,4096' '1' 'link-indirect-up-one1,link-indirect-down-one1,link-indirect-up-last1,link-direct-up' 1
Invoke-LinkBatch forms '2048' '1' 'link-indirect-up-one1,link-address-up-one1,link-offset-up-one1,link-anchor-up-one1,link-hint-up-one1,link-decoy-up-one1,link-unused-up-one1,link-same-up-one1,link-direct-up,link-indirect-up,link-offset-up' 1
Invoke-LinkBatch place '2048' '1' 'link-indirect-up-one1,link-indirect-up-one2,link-indirect-up-one16,link-indirect-up-one256,link-indirect-up-one512,link-indirect-up-one1024,link-indirect-up-one1536,link-indirect-up-one2047' 1
Invoke-LinkBatch wake '512,2048' '1' 'link-wake-up-one1,link-sleep-up-one1,link-route-up-one1,link-switch-up-one1,link-skip-up-one1,link-wake-down-one1,link-wake-up-last1' 1
Invoke-LinkBatch width '128,512' '2,8' 'link-indirect-up-one1,link-indirect-up-stride-one1,link-indirect-down-one1,link-direct-up' 1
Invoke-LinkBatch cuts '2048' '1' 'link-indirect-up-first2,link-indirect-up-first16,link-indirect-up-first512,link-indirect-up-first1024,link-indirect-up-last1024,link-indirect-up-every2,link-indirect-up-every16,link-indirect-up-every128,link-indirect-up-every512,link-indirect-up-every1024' 1
Invoke-LinkBatch scale '4096' '1' 'link-indirect-up-one1,link-indirect-up-last1,link-hint-up-one1,link-decoy-up-one1,link-offset-up-one1,link-anchor-up-one1' 1
Invoke-LinkBatch long '8192' '1' 'link-indirect-up-one1,link-indirect-up-last1,link-hint-up-one1,link-decoy-up-one1' 1
Invoke-LinkBatch edge '1023,1024,1025' '1' 'link-wake-up-one1,link-skip-up-one1,link-indirect-up-one1' 1
Invoke-LinkBatch pair '511,512,513' '2' 'link-wake-up-one1,link-wake-up-stride-one1' 1
Invoke-LinkBatch edit '256,512,1024,2048,4096' '1' 'link-wake-up-one1,link-skip-up-one1,link-wake-down-one1' 1
Invoke-LinkBatch depth '256,1024' '1,4' 'link-wake-up-one1,link-wake-up-stride-one1' 1
Invoke-LinkBatch both '1024' '1' 'link-indirect-flip,link-indirect-back,link-offset-flip,link-offset-back,link-indirect-up,link-indirect-down' 1
Invoke-LinkBatch letter '512,2048,4096' '1' 'link-marked-up-one1,link-beside-up-one1' 1
Invoke-LinkBatch pad '1023' '1' 'link-wake-up-one1,link-wake-up-one1-pad1,link-wake-up-one1-pad2,link-skip-up-one1,link-skip-up-one1-pad1,link-indirect-up-one1,link-indirect-up-one1-pad1' 1
Invoke-LinkBatch tiny '1008' '1' 'link-wake-up-one1-pad14,link-wake-up-one1-pad15,link-wake-up-one1-pad16,link-wake-up-one1-pad17' 1
Invoke-LinkBatch grid4 '1024,2048,4096' '1' 'link-indirect-up-one1,link-indirect-down-one1,link-indirect-up-last1,link-direct-up' 4
Invoke-LinkBatch forms4 '2048' '1' 'link-offset-up-one1,link-hint-up-one1,link-decoy-up-one1,link-unused-up-one1' 4
Invoke-LinkBatch wake4 '2048' '1' 'link-wake-up-one1,link-sleep-up-one1,link-route-up-one1,link-switch-up-one1,link-skip-up-one1' 4
Invoke-LinkBatch scale4 '4096' '1' 'link-hint-up-one1,link-decoy-up-one1,link-offset-up-one1,link-anchor-up-one1' 4
Invoke-LinkBatch edge2 '1023,1024,1025' '1' 'link-wake-up-one1,link-indirect-up-one1' 2
Invoke-LinkBatch edge4 '1023,1024,1025' '1' 'link-wake-up-one1,link-skip-up-one1,link-indirect-up-one1' 4
Invoke-LinkBatch pair4 '511,512,513' '2' 'link-wake-up-one1,link-wake-up-stride-one1' 4
Invoke-LinkBatch edit4 '512,1024,2048,4096' '1' 'link-wake-up-one1,link-skip-up-one1,link-wake-down-one1' 4
Invoke-LinkBatch long4 '8192' '1' 'link-indirect-up-one1,link-indirect-up-last1,link-hint-up-one1,link-decoy-up-one1' 4
Invoke-LinkBatch letter4 '512,2048,4096' '1' 'link-marked-up-one1,link-beside-up-one1' 4
Invoke-LinkBatch pad2 '1023' '1' 'link-wake-up-one1,link-wake-up-one1-pad1,link-wake-up-one1-pad2' 2
Invoke-LinkBatch pad4 '1023' '1' 'link-wake-up-one1,link-wake-up-one1-pad1,link-wake-up-one1-pad2,link-skip-up-one1,link-skip-up-one1-pad1,link-indirect-up-one1,link-indirect-up-one1-pad1' 4
Invoke-LinkBatch tiny4 '1008' '1' 'link-wake-up-one1-pad14,link-wake-up-one1-pad15,link-wake-up-one1-pad16,link-wake-up-one1-pad17' 4
```
