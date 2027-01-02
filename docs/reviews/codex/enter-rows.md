# Ctrl+Enter can leave one row reading the previous count

**A fill that should total 50 gives 32.** The second row still reads the first count. Changing its own count to 47 leaves the total at 32 instead of 68, even after saving, reopening and a full calculation. Entering the first formula in the top cell and using **Fill Down** worked in these examples.

## The old formula decides which row the new one reads

Use an ordinary worksheet in Classic. Column A holds a morning bird count and B an afternoon count. `@B:B` takes the value of B on the formula's row.

| Row | A | B | C | D |
|---:|---:|---:|---|---|
| 1 | 11 | 3 | empty | `=SUM(C1:C2)` |
| 2 | 29 | 7 | `=A1+@B:B` | |

1. Select C1 and press Shift+Down. With C1 active, type `=A1+@B:B` and press Ctrl+Enter.
2. C1 gives 14. C2 gives **18 rather than 36**. Undo returns to a blank C1 and 18 in C2. Redo restores 14 and 18. Save as XLSX, reopen and calculate fully.
3. Change A2 to 47. Save, reopen and calculate fully again.

| Starting C2 | Draft entered in C1 | Reference in C2 | First total | After changing A2 |
|---|---|---|---:|---:|
| Empty | `=A1+@B:B` | A2 | 50 | 68 |
| `=A1+@B:B` | `=A1+@B:B+0` | A2 | 50 | 68 |
| `=A1+@B:B` | `=A1+@B:B` | **A1** | **32** | **32** |

Start with 11 in both A cells and all three totals initially agree at 32. Only the first two change to 68. The saved formula in the last C2 reads `A1+B:B` rather than `A2+B:B`. The wrong reference survives without a cached result being used as evidence.

## Two ordinary fills create the same problem

Start with **no formulas in C**. Put 5, 11, 29 in A1:A3, 3 and 7 in B2:B3, and `=SUM(C2:C3)` in D1. With C2 active, fill C2:C3 twice using Ctrl+Enter.

| Draft | C2 | C3 | Sum |
|---|---:|---:|---:|
| `=A1+@B:B` | 8 | 18 | 26 |
| `=A2+@B:B` | 14 | **18** | **32** |
| Expected after the second fill | 14 | 36 | 50 |

The first fill correctly puts `=A2+@B:B` in C3. That is exactly what the second fill types in C2. A third identical fill changes nothing. Reopening between the first two fills makes no difference.

[Lean](cases/EnterRows.lean) predicted the location before the two-fill trials. If the first fill reads a count a positive number of rows above, only the row that far below the active cell can retain the wrong reference. It also proved that repeating the second fill leaves the model unchanged. I tried six heights from 2 to 65, six offsets from 1 to 64, with and without reopening between fills. In 216 trials, all 40 wrong totals occurred at the predicted intersections. Adding `+0` or using Fill Down gave the intended result every time.

## A correct total can hide two wrong rows

Use A1:A3 = 29, 11, 47 and B1:B3 = 1, 2, 3. Start C2 and C3 at `=A1+@B:B`. Fill C1:C3 with that formula from C1. The intended results are **30, 13, 50**. Classic gives **30, 31, 32**. Both add to 93. Change A1 from 29 to 30. The total rises to 96 instead of 94.

Lean proved why this works for any number of pairs equally far above and below the active count. Repeating the middle count preserves the sum, but the edit then counts once for every row. In 96 native trials, all starting totals agreed. In 48, editing the active count exposed the wrong sum. These included typing the formula and accepting it with F2 and Ctrl+Enter. The other 48 used `+0` or ordinary `A1+B1` references. I checked the rows as well as the sum after reopening.

## Which check found it?

I first modeled a different property: editing two disjoint groups of visible rows should give the same result in either order. All 1,008 native trials passed with Clear Contents, literal entry and formula entry. Reading the code then suggested a destination that already showed the draft. **TLC predicted this failure before the worksheet run.** The [model](cases/EnterRows.tla) asks whether each filled cell reads its own row and whether changing a count updates exactly one cell.

TLC chose rows 1 and 2, C1 active and C2 already reading A1. Before entry the two source rows were `empty, 1`. After entry they were `1, 1` instead of `1, 2`. With equal counts, changing A1 then updates both rows and changing A2 updates neither. Disabling reuse in the model passed all three checks and completion in 1,680 states.

I replayed 640 histories with two to four selected rows, including gaps, varying the active cell, old formulas, exact draft versus `+0`, and which count changed after reopening. Classic agreed with the model in all 4,480 states. **244 files had wrong references** in 360 cells. In 108 histories the total missed the edit and in 76 it counted the edit more than once. In the other 60 the final sum was right despite a wrong reference. This tests the application on those histories only. Lean proves the arithmetic and reference rules of the model.

## Preserving a single formula overrides the fill

[Classic promises relative references move per cell](../../user/classic-grid.md#L41). The [editor](../../../apps/dna-skin-runtime/src/client.rs#L1636-L1680) sends the active cell, selection and one draft to [the workbook service](../../../crates/calc-skin-host/src/batch.rs#L1383-L1405). The [host](../../../crates/calc-host/src/session.rs#L3840-L3856) relocates the reference, then calls `as_shown` on **each destination with the original draft**. When the old formula displays that exact text with an added `@`, [the old formula wins](../../../crates/calc-host/src/shown.rs#L66-L79).

The [single-cell repair](https://github.com/DnaCalc/DnaCalc/commit/9660272912d9842d29c5de5bdd29e3271c9503cc) protects accepting what the Formula Bar shows. Keep that protection at the active cell. Other cells should receive the relocated formula regardless of what was there. The [existing reentry test](../../../crates/calc-host/tests/entry_formats.rs#L665-L680) uses one cell. The [Classic selection test](../../../apps/dna-shell/tests/session.rs#L2824-L2864) starts with empty destinations. Check linked workbook references at the same decision point as well. I have not established a failure for those.

## Run the checks

```sh
bash docs/reviews/codex/cases/enter-rows.sh target/enter-rows
lean docs/reviews/codex/cases/EnterRows.lean
```

The [native case](cases/enter-rows.sh) drives Classic's editor and workbook service. Only the final comparison failed, for the two exact matches with an existing formula. The four controls passed. This reproduced on clean isolated Linux master `92c2d5a0feafcd35ac27a8bb86f9211e8ebddd35` and the earlier `a340cdad0` and `a0fcdf7bf` builds. The existing Classic selection test passed on `92c2d5a0f`. All 640 XLSX pairs from the first and last builds matched part for part. No browser or live Excel.

[Windows Excel set 37](../codex-answers.md#L144) confirms the repair for [Ctrl+Enter over an existing formula](excel-questions/enter-rows.md). The native case passed on `10abf90b0`.

For [TLC 2.19](README.md#calculation-progress-and-parallel-results), set `TLA2TOOLS_JAR` to the absolute jar path. Each single-invariant run should give a counterexample. The last run checks the alternative rule only in the model.

```sh
mkdir -p target/enter-trace
cp docs/reviews/codex/cases/EnterRows.{tla,cfg} target/enter-trace/
cd target/enter-trace
for check in EachRow OnlyOne NoMiss; do
    sed "s/^INVARIANTS .*/INVARIANT $check/" EnterRows.cfg > "$check.cfg"
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config "$check.cfg" EnterRows.tla
done
sed 's/Reuse = TRUE/Reuse = FALSE/' EnterRows.cfg > Move.cfg
java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config Move.cfg EnterRows.tla
```
