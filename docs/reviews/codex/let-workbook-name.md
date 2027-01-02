# A local Größe breaks a reference to the workbook's GRÖSSE

**Apply Names can turn 198 into zero without changing the input.** The same happens when renaming a workbook name. After changing the input from 99 to 47, the formula still gives zero instead of 94, even after saving, reopening and recalculating. Without IFERROR the cell shows `#NAME?`.

## One formula already disagrees with Excel

Define the workbook name `Größe` as `=99`. Enter `=LET(Größe,21,GRÖSSE*2)`. DNA Calc gives `#NAME?`. [Excel 16.0 build 20326 gave 198](../../../crates/calc-value/src/name_case.rs#L14-L40). The local name contains `ß`. The reference contains two letters, `SS`. Excel treats them as different for a LET parameter, so it reads the workbook name. Change the reference to `GRÖßE` and both give 42.

In a new workbook try either command below. These two examples check whether DNA Calc preserves a working calculation. [How Windows Excel rewrites the formulas](excel-questions/let-workbook-name.md) is a separate question.

1. Put 99 in Sheet1!A1. Define the workbook name `GRÖSSE` as `=Sheet1!$A$1`. Enter `=LET(Größe,21,A1*2)` in B1 and `=IFERROR(LET(Größe,2,A1*Größe),0)` in C1. Both show 198.
2. Select B1:C1 and apply `GRÖSSE` with **Formulas > Define Name > Apply Names**, allowing relative references. Alternatively start with the name `Seen` instead, use `Seen` in place of `A1` in both formulas and rename it to `GRÖSSE` in Name Manager.
3. Undo, redo, change A1 to 47, run Calculate Full, save as XLSX and reopen.

| State | B1 | C1 | Twice the named cell outside LET |
|---|---:|---:|---:|
| Before the command or after Undo | 198 | 198 | 198 |
| After the command or Redo | `#NAME?` | **0** | 198 |
| After the edit and reopening | `#NAME?` | **0** | 94 |

Both commands leave B1 showing `=LET(Größe,21,GRÖSSE*2)` in the Formula Bar. **Using `Sheet1!GRÖSSE` inside LET worked** in this one-sheet example with no competing sheet name. The qualified reference gave 198 and then 94. Keeping `A1` also avoids the problem.

## Two comparisons disagree before the first save

The [existing test for the Excel answer](../../../crates/calc-host/tests/names.rs#L620-L643) passes. Its [helper](../../../crates/calc-host/tests/names.rs#L54-L80) sends the interpreted formula straight to the host. [Worksheet entry](../../../crates/calc-host/src/session.rs#L4039-L4078) first converts the text to [the form stored in the file](../../../crates/calc-doc/src/save/file_form.rs#L142-L171).

That conversion [uppercases declarations and references](../../../crates/calc-fml/src/array_form.rs#L442-L462). Both become `GRÖSSE`. It [marks the reference as a local parameter](../../../crates/calc-fml/src/array_form.rs#L654-L683), giving `_xlfn.LET(_xlpm.Größe,21,_xlpm.GRÖSSE*2)`. The [compiler](../../../crates/calc-fml/src/eval/compile.rs#L1031-L1033) uses the [one-character comparison](../../../crates/calc-fml/src/eval/compile.rs#L2806-L2808) instead. It finds no local match and [looks for the defined name with the prefix still attached](../../../crates/calc-fml/src/eval/compile.rs#L1088-L1090).

The [repaired Apply Names check](../../../crates/calc-fml/src/reference/apply_names.rs#L93-L105) correctly distinguishes these two spellings. The error comes afterward. The [previous case](applied-name.md) actually read a local number. This one loses a workbook lookup, even with no command. Use the compiler's parameter comparison when deciding where to write `_xlpm.`.

[Function calls](../../../crates/calc-fml/src/array_form.rs#L871-L879) use the same lookup. Define `GRÖSSE` as `=LAMBDA(Counted,Counted*2)` in a fresh workbook. With A1 at 47, `=GRÖSSE(A1)` and `=LET(Größe,GRÖSSE(A1),Größe)` both give 94. `=LET(Größe,21,GRÖSSE(A1))` gives `#NAME?`. The file stores `_xlpm.GRÖSSE(A1)` in the third formula only. Changing the local name to `Gröẞe` restores 94.

## Changing only the marker reverses the result

I changed copies of 32 saved files, leaving the cached answers and every other part alone. In 24 I removed `_xlpm.` only from the mistaken references. In eight controls with `Gröẞe` (capital `ẞ`) I added it to the corresponding references. After reopening and rebuilding the calculation, **all 2,784 wrong results recovered and 928 correct results became zero**. The other 1,248 results stayed the same. The Formula Bar and FORMULATEXT agreed across each pair. Entering those 4,960 displayed formulas again in a new column brought back the original answers, including every wrong zero.

The [Lean model](cases/LocalMarker.lean) proves when a marker reaches the reference in nested expressions and why an initial zero hides the difference. It assumes which names compare equal. It does not prove the Unicode rules or the Rust implementation. It generated all 155 paths one to three layers deep: LET or LAMBDA body, LET value, LAMBDA argument or a LET using an unrelated name. A body doubles the inner result. A value or argument passes it through.

For each of Apply Names and rename I varied workbook or sheet scope, initial input 99 or 0, and six pairs: `Größe`/`GRÖSSE`, `Kır`/`KIR`, `Straße`/`Strasse`, `Gröẞe`/`GRÖSSE`, `Æther`/`Aether` and `Robins`/`Wrens`. Only the first three pairs failed, in 116 of 155 paths each. Across 48 trials per build, **2,784 of 7,440 reopened formulas gave zero incorrectly**. Half looked right until A1 changed. All 133,920 calculated numbers and FORMULATEXT readings in 432 states followed the predictions, including Undo and Redo of both edits. I checked 96 definitions, 96 inputs and 29,760 saved formulas and results per build. All 96 file pairs matched part for part.

## Run the case

The [workbook test](cases/entry.rs#L4244-L4310) failed only the final comparison on clean isolated `8af20628793872ad8d9cc3b42ae6ce6ee3f24ffc` and the earlier `994d53f857e8f04a95ef4fd18670c99a67e3dc9f` build. The longer trials ran on both. The file experiment used the first build. These were native Linux runs through workbook commands, without a browser, physical keys or live Excel.

From the repository root with Rust, Bash and jq, run the workbook test and the independent model (Lean 4.29.1) separately:

```sh
bash docs/reviews/codex/cases/entry.sh let_workbook_name target/let-workbook-name
lean -DwarningAsError=true docs/reviews/codex/cases/LocalMarker.lean
```
