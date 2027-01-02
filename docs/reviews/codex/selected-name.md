# F9 can replace 11 with an unrelated 29

**Selecting a local name in the Formula Bar and pressing F9 can put the wrong number in the formula.** The workbook's evaluation trace shows 11 for that exact selection. F9 inserts 29. Pressing Enter saves the change, and recalculating after reopening still gives 29. Before Enter, Ctrl+Z restores the expression and its selection. Escape cancels the edit.

## Two copies start at 11

1. Enter `=LET(birds,29,LAMBDA(birds,LET(nests,birds,nests))(11))` in A1 and B1. Both show **11**. The call passes 11 as `birds`. This parameter hides the outer 29. Inside the call, `nests` is another name for that 11.
2. In A1's Formula Bar select only the **last** `nests`. Press F9. The draft changes to `=LET(birds,29,LAMBDA(birds,LET(nests,birds,29))(11))`.
3. Press Enter. A1 shows **29** and B1 still shows **11**. Undo returns both to 11. Redo, save, reopen and recalculate. The two values are again 29 and 11.

[Classic promises the selected expression's value](../../user/classic-grid.md#L19). When a part needs a LAMBDA parameter, [the formula kernel says to refuse](../../../crates/calc-formula-kernel/src/parts.rs#L1-L9). Either retaining the formula with an explanation or giving the actual value avoids changing 11 to 29. No claim about [Excel's F9 behavior](excel-questions/selected-name.md).

| Selection or change | Observed in DNA Calc |
|---|---|
| Select `birds` in `LET(nests,birds,nests)` or select that entire LET | F9 reports that `birds` is a LAMBDA parameter. The draft stays intact. |
| Give `nests` the constant 7 instead | F9 inserts 7. Both copies still give 7. |
| Remove the outer LET: `=LAMBDA(birds,LET(nests,birds,nests))(11)` | The final `nests` becomes `#NAME?`. With a workbook name `birds` equal to 47 it becomes 47. |
| Use `=LET(birds,29,SUM(MAP({11;13},LAMBDA(birds,LET(nests,birds,nests)))))` | The same substitution changes **24 to 58**. The two calls get 11 and 13. Neither gets 29. |

## Only the selected words get checked

[Classic sends the selection](../../../apps/dna-kit/src/session.rs#L1798-L1827) to [the workbook](../../../crates/calc-skin-host/src/query.rs#L2249-L2265). The [list of local names](../../../crates/calc-fml/src/assist.rs#L757-L868) includes both definitions of `birds` and the definition of `nests`. The [parameter check](../../../crates/calc-formula-kernel/src/parts.rs#L64-L85) sees only the words in the selection. It sees `nests` but never follows its definition back to `birds`.

The [temporary formula](../../../crates/calc-formula-kernel/src/parts.rs#L86-L101) includes LET definitions but drops the intervening parameter. For A1 this leaves `=LET(birds,29,nests,birds,nests)`. The outer 29 becomes visible. The [whole-formula trace](../../../crates/calc-skin-host/src/query.rs#L3388-L3418) evaluates the actual call and records 11 at the same text position. [Notebook](../../../apps/dna-view-notebook/src/stage.rs#L711-L734) asks the same selection question. I tested the query with both settings of `calls`, not the Notebook UI.

Across 192 single-call selections I varied the argument, the outer LET and the workbook definition. All 192 trace values agreed with their cells. The selection query refused 72, matched 57 and gave **63 different answers**. Both settings gave the same replies. Equal numbers can hide a mistake: with both the outer name and the argument set to 11, F9 gave 11. Changing only the argument to 13 left F9 at 11.

## A reference to a fixed cell breaks the chain

[Lean](cases/SelectedName.lean) checks a small model. Each successive name either adds one to its predecessor or reads a cell holding 7. For any chain length, changing the starting value changes the answer exactly when the starting values differ and every step uses its predecessor. This proves a property of these chains, not of the Rust code.

I tried all 62 chains of length one to five with a single call and with MAP over 11 and 13. For the name outside the call I used an outer LET equal to 29, a workbook name equal to 47 or no name. Each trial ran both on a new sheet and after reopening it before F9. All **744** trials matched the predictions: **40 wrong numbers and 20 errors**, with 684 unchanged results. I checked the formulas and values in every saved file. The two starting conditions agreed in all 372 pairs. Only the order of XML attributes differed in ten pairs.

## Reproduce on Linux

The [native case](cases/selected-name.sh) failed only its final comparison on a clean isolated build of `38f986b5f7aa03e3fc022a07b7e38ebff70cca29` and again at `39161c37a82f65270668ebfc33e73c53cc4c9850`. The intervening changes affected tools and documentation. All 84 files in a repeat sample matched the earlier build part for part. The test uses Classic's editor key handler and the real workbook service. It checks calculated results, not just the saved values. No physical keys, browser or live Excel.

```bash
bash docs/reviews/codex/cases/selected-name.sh target/selected-name
```

The separate Lean check prints the 62 prediction rows. Each line gives the chain (`1` adds one, `0` reads 7), then the results starting from 11, 13, 29, 47 and an undefined name.

```bash
lean docs/reviews/codex/cases/SelectedName.lean
```
