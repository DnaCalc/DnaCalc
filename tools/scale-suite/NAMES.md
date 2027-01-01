# An IF formula can evaluate the same chain of workbook names thousands of times

A workbook with **16 output formulas** took **1,178 ms** to recalculate
after a one-cell edit in DNA. Restoring the input took 1.93 ms. Repeating
the edit took 1,130 ms. Using LET to read each preceding name once reduced
that repeat to **2.31 ms**. Excel took **16.57 and 3.22 ms** respectively
on the repeat. Excel also slowed with increasing depth, especially at
the largest sizes.

[Generator](names.ps1) · [Shapes and bounds](README.md#repeated-use-of-defined-names) · [Measurements](names-87a815143.csv)

## The edit changes which branch runs

`Step_0` is `Sheet1!$A$1+0`. Each successive workbook name uses the prior
one. For example, `Step_2` is `IF(Step_1=1,1,Step_1+1)`. There is no
cycle. With A1 at 1, the first test succeeds at each level. With A1
at 2, the condition and the selected branch both use the preceding name.
At depth D the expected result is 1 or D + 2. Each B formula removes
the expected D increment and adds its row. Every output must equal
its row plus A1 through 1 → 2 → 1 → 2.

The response batch uses 13 levels above the base. Full is a subsequent
full calculation at 1. Edit, restore and repeat are the three writes.
All times in this report are medians in ms unless noted.

| Shape | Readers | D | DNA full | Edit | Restore | Repeat | Excel full | Edit | Restore | Repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| guard | 16 | 13 | 1.93 | 1178.00 | 1.93 | 1130.39 | 7.48 | 39.66 | 16.61 | 16.57 |
| input | 16 | 13 | 1.20 | 2.91 | 1.20 | 2.05 | 2.63 | 12.32 | 5.54 | 4.02 |
| local | 16 | 13 | 2.42 | 3.46 | 2.50 | 2.31 | 4.98 | 14.85 | 4.90 | 3.22 |
| split | 16 | 13 | 1.72 | 10.50 | 1.17 | 10.98 | 3.30 | 20.01 | 3.75 | 5.22 |
| shared | 16 | 13 | 0.55 | 82.17 | 0.82 | 70.29 | 10.95 | 31.35 | 7.67 | 7.41 |
| cells-guard | 16 | 13 | 0.72 | 1.14 | 0.59 | 0.62 | 3.20 | 13.97 | 5.27 | 6.40 |

* **guard** is the IF above. Its fastest DNA repeat was 1,023 ms
  across three trials. Only 0.46 ms of the median initial edit was
  dispatch. The slowdown comes after dispatch.
* **local** binds the prior name once, as in
  `LET(term,Step_1,IF(term=1,1,term+1))`. Its slowest DNA repeat was
  2.40 ms. **input** tests A1 directly instead of testing the preceding
  result. All cases use the same values and level count.
* **split** stores the middle level in C1. **shared** stores the final
  level in C1. Even with only one helper formula, its position matters.
  **cells-guard** uses the identical recurrence down C and reads the
  final cell. That control retains all the original names unused.

## Growth with depth

With eight readers, increasing depth from seven to fourteen raised
the guard repeat from 8.61 to 999.47 ms. The restore stayed near 1 ms.
The levels batch also includes **gated**, which conditionally repeats
a name inside MIN, and **both**, which always reads it twice. The latter
is expensive even on full calculation at 1.

| D | DNA guard restore | Repeat | Local repeat | Gated repeat | Both full | Excel guard repeat | Local repeat | Both full |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 0.59 | 1.27 | 0.47 | 1.43 | 0.99 | 2.28 | 2.27 | 1.51 |
| 7 | 1.00 | 8.61 | 0.82 | 12.34 | 5.53 | 1.74 | 3.30 | 5.08 |
| 8 | 1.04 | 23.06 | 0.60 | 17.06 | 13.19 | 3.82 | 5.15 | 2.77 |
| 9 | 1.24 | 35.78 | 0.86 | 37.11 | 28.87 | 3.46 | 6.50 | 2.04 |
| 10 | 1.62 | 71.34 | 0.67 | 84.85 | 47.82 | 3.26 | 2.20 | 2.63 |
| 11 | 1.43 | 128.90 | 1.11 | 156.15 | 100.51 | 7.50 | 3.39 | 3.01 |
| 12 | 1.59 | 381.31 | 1.21 | 358.73 | 242.11 | 6.23 | 4.45 | 5.46 |
| 13 | 1.64 | 518.70 | 1.34 | 672.77 | 480.26 | 10.59 | 7.55 | 7.40 |
| 14 | 1.17 | 999.47 | 1.20 | 1336.26 | 919.73 | 14.75 | 2.27 | 18.33 |

For 16 readers and ten levels in the compare batch, two written uses
alone were insufficient to reproduce the slowdown. IF and CHOOSE with
the uses on alternative branches stayed fast. Both MIN operands being
evaluated, or the second being enabled by A1, made a large difference.
The LET and helper-cell versions remove most of that cost.

| Shape | Readers | D | DNA full | Edit | Restore | Repeat | Excel full | Edit | Restore | Repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| chain | 16 | 10 | 1.17 | 1.86 | 1.41 | 1.28 | 2.76 | 4.34 | 2.54 | 1.96 |
| branch | 16 | 10 | 1.40 | 1.87 | 3.25 | 2.47 | 1.72 | 13.02 | 8.64 | 8.24 |
| choose | 16 | 10 | 1.18 | 1.79 | 1.24 | 1.27 | 2.48 | 6.57 | 2.77 | 2.94 |
| both | 16 | 10 | 130.15 | 96.15 | 97.98 | 89.69 | 6.86 | 5.77 | 5.78 | 3.77 |
| gated | 16 | 10 | 1.90 | 141.40 | 1.97 | 133.69 | 1.76 | 5.85 | 2.06 | 3.94 |
| lazy | 16 | 10 | 1.49 | 1.14 | 1.47 | 0.92 | 1.65 | 12.92 | 2.59 | 4.52 |
| let | 16 | 10 | 1.21 | 1.48 | 1.30 | 1.16 | 2.33 | 5.43 | 2.34 | 2.25 |
| cells-branch | 16 | 10 | 0.38 | 0.72 | 0.33 | 0.23 | 3.70 | 7.32 | 1.63 | 2.78 |
| cells-both | 16 | 10 | 0.36 | 0.64 | 0.46 | 0.39 | 1.81 | 4.20 | 2.01 | 1.78 |
| cells-gated | 16 | 10 | 0.37 | 0.73 | 0.42 | 0.37 | 2.07 | 5.87 | 2.69 | 1.79 |

## Reader count and helper placement

Repeat times in the surface batch. The cost depends on both reader
count and depth. At ten levels, raising the number of readers from
4 to 128 raised guard time from 31.94 to 1,081.51 ms. Shared stayed
around 10 ms, since the final name was read from one helper cell.

| N | D | DNA guard | Local | Split | Shared | Excel guard | Local | Split | Shared |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 4 | 0.80 | 0.53 | 0.51 | 0.46 | 1.96 | 5.33 | 5.59 | 3.16 |
| 4 | 7 | 4.30 | 0.48 | 0.79 | 1.70 | 2.05 | 2.03 | 2.26 | 4.21 |
| 4 | 10 | 31.94 | 0.58 | 1.07 | 9.63 | 3.47 | 1.88 | 3.60 | 3.15 |
| 32 | 4 | 4.08 | 1.97 | 1.30 | 1.17 | 3.13 | 2.78 | 2.59 | 4.68 |
| 32 | 7 | 32.99 | 2.49 | 3.56 | 1.63 | 3.96 | 2.78 | 1.58 | 3.60 |
| 32 | 10 | 281.34 | 3.99 | 3.77 | 9.60 | 5.12 | 1.94 | 2.05 | 2.38 |
| 128 | 4 | 17.15 | 4.25 | 4.46 | 1.79 | 1.86 | 3.79 | 1.84 | 2.98 |
| 128 | 7 | 157.19 | 7.73 | 12.85 | 2.60 | 5.13 | 4.36 | 5.33 | 3.37 |
| 128 | 10 | 1081.51 | 10.54 | 15.90 | 9.84 | 10.98 | 4.01 | 1.85 | 3.45 |

### Moving a single helper between levels

In the helpers batch only **one** additional formula cell, C1, holds
the selected level. It feeds the next name or, at the final level,
all the readers. With 16 readers and 12 levels, taking level 7 or 8
out of the repeated calculation gave repeat medians around 2.5 ms.
Level 0 took 234 ms and level 12 took 22 ms. The two endpoint controls
without C1 are guard and local.

| Shape | DNA edit | Restore | Repeat | Excel edit | Repeat |
| --- | ---: | ---: | ---: | ---: | ---: |
| guard | 410.12 | 1.89 | 408.59 | 9.03 | 4.93 |
| at0 | 222.75 | 2.51 | 234.16 | 4.74 | 4.00 |
| at1 | 109.04 | 1.99 | 113.04 | 4.39 | 3.01 |
| at2 | 71.57 | 2.07 | 56.63 | 5.52 | 3.95 |
| at3 | 28.91 | 1.51 | 28.76 | 6.47 | 2.29 |
| at4 | 13.05 | 0.88 | 14.21 | 4.90 | 1.73 |
| at5 | 8.13 | 1.19 | 8.01 | 3.25 | 1.70 |
| at6 | 4.89 | 0.77 | 4.41 | 3.08 | 1.58 |
| at7 | 2.74 | 0.73 | 2.51 | 2.95 | 1.46 |
| at8 | 3.60 | 0.66 | 2.48 | 2.67 | 3.88 |
| at9 | 4.47 | 0.64 | 4.29 | 6.63 | 1.94 |
| at10 | 6.32 | 0.79 | 6.03 | 7.87 | 2.14 |
| at11 | 12.95 | 0.67 | 12.45 | 5.25 | 2.26 |
| at12 | 23.11 | 0.43 | 21.70 | 3.95 | 2.78 |
| local | 1.52 | 1.08 | 1.21 | 3.04 | 1.65 |

This curve fits the cost of calculating the first K levels once in C1,
then the remaining D − K levels in each reader. Moving the helper later
reduces repetition across readers but increases the work inside C1.
The best position in this table depends on this particular reader count
and expression.

## A single spill can repeat the same work

Each array case publishes just one anchor. It adds a check of the final
name to SEQUENCE and A1. MAP executes the check inside the lambda.
Capture moves it to LET outside MAP. Vector adds it directly to SEQUENCE.
The check contributes zero when correct and 1,000 otherwise. Guard is
the original set of N individual formulas. The table shows repeat times.

| N | D | DNA guard | MAP | Capture | Vector | Excel guard | MAP | Capture | Vector |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 4 | 0.79 | 0.94 | 0.62 | 0.65 | 1.41 | 1.59 | 1.48 | 2.15 |
| 4 | 8 | 10.07 | 6.53 | 2.09 | 2.92 | 2.66 | 2.75 | 1.58 | 1.92 |
| 4 | 10 | 25.93 | 35.84 | 8.45 | 7.33 | 3.32 | 3.11 | 2.49 | 2.58 |
| 32 | 4 | 3.34 | 4.05 | 0.75 | 0.59 | 1.84 | 2.52 | 2.38 | 1.75 |
| 32 | 8 | 41.62 | 60.04 | 2.81 | 2.72 | 3.10 | 3.98 | 2.20 | 1.98 |
| 32 | 10 | 201.42 | 270.53 | 9.11 | 7.99 | 4.28 | 11.59 | 1.82 | 2.50 |
| 128 | 4 | 16.88 | 15.28 | 0.90 | 0.94 | 2.03 | 2.65 | 1.48 | 2.21 |
| 128 | 8 | 212.59 | 230.04 | 3.16 | 2.76 | 3.86 | 12.51 | 1.98 | 2.72 |
| 128 | 10 | 986.72 | 1031.53 | 9.61 | 8.84 | 6.20 | 44.56 | 2.55 | 2.67 |

With 128 outputs at D = 10, moving the check outside MAP reduced DNA
repeat time from 1,031.53 to 9.61 ms. Excel also benefited, going from
44.56 to 2.55 ms. A single anchor alone does not prevent repeated work.

The wide batch keeps depth at six and increases the number of outputs.
Repeat times in ms and median DNA peak private memory at 2,048 outputs
in MiB. With 2,048 results the MAP spill reduced peak memory relative
to individual formulas, but both still took over 600 ms to repeat.

| Shape | DNA 512 | DNA 2048 | Excel 512 | Excel 2048 | DNA peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| guard | 179.86 | 692.82 | 3.56 | 8.54 | 56.71 |
| local | 19.29 | 75.01 | 2.23 | 3.68 | 24.75 |
| cells-guard | 4.57 | 15.71 | 2.39 | 2.07 | 9.50 |
| map | 166.02 | 641.11 | 13.34 | 45.18 | 15.91 |
| capture | 1.72 | 6.45 | 2.26 | 2.77 | 5.95 |
| vector | 1.35 | 3.31 | 3.57 | 2.40 | 6.09 |

## Where to look in the source

[Name lowering](https://github.com/DnaCalc/DnaCalc/blob/87a815143507bebe546bf32a1f616fef8345bee4/crates/calc-fml/src/eval/compile.rs#L2416)
can reuse the compiled block for a name. [Execution](https://github.com/DnaCalc/DnaCalc/blob/87a815143507bebe546bf32a1f616fef8345bee4/crates/calc-fml/src/eval/run.rs#L1840)
checks for an active invocation and enters the body on a new call.
For guard at 2, if each executed reference invokes its preceding name
again, the number of bodies evaluated per reader follows
T(0) = 1 and T(D) = 1 + 2 × T(D − 1), giving 2^(D + 1) − 1.
Restoring 1 would require only D + 1. At D = 13 those predictions
are 16,383 versus 14. Such growth fits the data. No invocation
counter was added, and timings alone cannot establish Excel's internal
strategy.

### Time keeps growing after memory levels off

For 64 readers the trace batch shows the median process peak private
memory through the initial calculation and through the whole run (MiB).
The `both` case evaluates both MIN operands from the start. The `guard` case starts on the
cheap branch and only reaches the expensive branch on edit. The `let` case binds
the MIN operand once.

| D | Both initial | Lifetime | Let initial | Lifetime | Guard initial | Lifetime | Both full (ms) |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 6 | 4.07 | 5.52 | 2.79 | 3.48 | 2.79 | 4.74 | 30.75 |
| 7 | 5.19 | 7.76 | 2.89 | 3.64 | 2.90 | 5.91 | 57.00 |
| 8 | 7.45 | 12.20 | 3.03 | 3.79 | 2.98 | 8.09 | 105.08 |
| 9 | 11.88 | 20.83 | 3.07 | 3.73 | 3.02 | 12.58 | 261.90 |
| 10 | 11.81 | 21.43 | 3.13 | 3.84 | 3.08 | 12.78 | 373.15 |
| 11 | 11.79 | 21.42 | 3.15 | 3.98 | 3.15 | 12.89 | 716.17 |

At D = 9 the repeated-use model predicts 1,023 name invocations per
formula. At D = 10 it predicts 2,047. DNA
[retains up to 1,024 invocation records](https://github.com/DnaCalc/DnaCalc/blob/87a815143507bebe546bf32a1f616fef8345bee4/crates/calc-fml/src/eval/mod.rs#L908)
and [counts further calls](https://github.com/DnaCalc/DnaCalc/blob/87a815143507bebe546bf32a1f616fef8345bee4/crates/calc-fml/src/eval/run.rs#L3982).
The [engine stores these records with read information](https://github.com/DnaCalc/DnaCalc/blob/87a815143507bebe546bf32a1f616fef8345bee4/crates/calc-engine/src/recalc.rs#L9715).
That limit fits the plateau at about 12 MiB after the first calculation
for `both`. The full calculation time still rose from 262 to 716 ms over
levels 9–11. Process peaks do not isolate allocation by component.

## How to reproduce

From the repository root use PowerShell 7 on Windows. Each command
chooses its own new output directory. The comments name the CSV batches.

```powershell
cargo build --locked --profile perf -p xtask-harness
$options=@{Names=$true;Runs=3;PrivateMiB=768;Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'chain,branch,choose,both,gated,lazy,let,cells-branch,cells-both,cells-gated' -Readers '16' -Levels '6,10' # compare
& ./tools/scale-suite/run.ps1 @options -Shapes 'guard,input,local,split,shared,cells-guard' -Readers '16' -Levels '5,10,13' # response
& ./tools/scale-suite/run.ps1 @options -Shapes 'guard,local,gated,both' -Readers '8' -Levels '4,7,8,9,10,11,12,13,14' # levels
& ./tools/scale-suite/run.ps1 @options -Shapes 'guard,local,split,shared' -Readers '4,32,128' -Levels '4,7,10' # surface
& ./tools/scale-suite/run.ps1 @options -Shapes 'guard,map,capture,vector' -Readers '4,32,128' -Levels '4,8,10' # arrays
& ./tools/scale-suite/run.ps1 @options -Shapes 'guard,at0,at1,at2,at3,at4,at5,at6,at7,at8,at9,at10,at11,at12,local' -Readers '16' -Levels '12' # helpers
& ./tools/scale-suite/run.ps1 @options -Shapes 'both,let,guard' -Readers '64' -Levels '6,7,8,9,10,11' # trace
& ./tools/scale-suite/run.ps1 @options -Shapes 'guard,local,cells-guard,map,capture,vector' -Readers '512,2048' -Levels '6' # wide
```

Measurements at `87a815143507bebe546bf32a1f616fef8345bee4` reused
the optimized Windows x64 perf binary built at
`a7b7431a844227367dad3d08ea6b8e28ea4beee8`.
The benchmark, dependency graph, name handling and workbook paths
matched. Intervening changes for blank arguments, lifted multi-cell
arguments, GROUPBY and macro permissions do not affect the cases here.
Harness SHA-256
`DE8E7A4BCF8501E061E3C4EC99C4A772D03840E15BE87002B4A68BBC85E470FB`.
One requested DNA worker. Private Excel 16.0 build 20729 reported 16
calculation threads. These are observations on a shared PC. In
particular, short COM calls vary and Excel and DNA timings include
different overheads. Compare trends and controls within each engine.

Three runs per point, using a fresh DNA process for each trial. The
CSV uses microseconds and bytes and includes timing ranges. Open, first
calculation, subsequent full calculation, writes and save are separate.
Writes include dispatch. Peak private bytes cover the DNA process
through saved-file checks. Excel opened the same hash-checked workbooks
read-only, ran a warm-up and CalculateFull, then recalculated automatically
on each write. Excel timings include COM. In-formula checks are included.
Generation and external checks are outside calculation timers. This family
does not measure navigation or Excel memory.

All 573 paired trials passed, covering 185 distinct configurations.
Six configurations repeat in another batch. Verified workbook and sheet
XML including name definitions, hashes, exact outputs, DNA publication
counts, saved caches and reopened calculations, Excel spill boundaries,
private desktop guards and medians. The largest DNA process peak was
56.71 MiB private.
