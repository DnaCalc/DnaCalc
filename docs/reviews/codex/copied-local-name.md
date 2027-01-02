# Copy Sheet replaces a local definition

**A formula that means 29 starts following A1 on the copy.** Its text still reads `=Æther`. The original sheet still gives 29. The copy gives 11, then 47 after an edit to A1. Saving, reopening and rebuilding keep 47. This can happen when the workbook and the worksheet define a name with different spellings that formulas treat as equivalent.

## One cell and one formula

1. In a new workbook put 11 in `Sheet1!A1`. Use Define Name to create `Aether` with scope Workbook and **Refers to** `=Sheet1!$A$1`.
2. Define `Æther` with scope Sheet1 and **Refers to** `=29`. The first letter is `Æ` (U+00C6). Enter `=Æther` in B1. It gives **29**.
3. Use Move or Copy, select **Create a copy** and put it at the end of this workbook. B1 on the copy gives **11**. Change A1 on the copy to 47. B1 gives **47**. Undo the edit and it gives 11. Redo, save and reopen and it gives 47.

The copy should keep the sheet's constant. Using `Æther` in both scopes kept **29** throughout. So did using `Aether` for the workbook name but giving it `=11` instead of a reference to A1. Both controls start with the same values as the failing case.

## The saved file distinguishes a changed definition from a stale result

In a second version I entered `=Æther` in A3, `=Aether` in A4 and `=A3+A4` in A5. Both spellings read the local 29. After changing A1 on the copy, the original total was **58** and the copy saved **94**. The formulas stayed identical. These are the three definitions in `xl/workbook.xml`:

| Scope | Name | Saved definition |
|---|---|---|
| Workbook | `Aether` | `Sheet1!$A$1` |
| Sheet1 | `Æther` | `29` |
| Sheet1 (2) | `Æther` | `'Sheet1 (2)'!$A$1` |

With A1 initially **29**, both totals look right after copying. Only the later edit reveals the changed definition. A local reference to A2 holding 29 instead of a constant failed the same way.

## Two name comparisons disagree

[Define Name](../../../apps/dna-kit/src/dialogs/define_name.rs#L186-L204) accepts a scope. [Move or Copy](../../../apps/dna-kit/src/dialogs/sheet_tabs.rs#L100-L110) sends [Copy Sheet](../../../crates/calc-skin-host/src/batch.rs#L1132-L1157) to the workbook. The [copy code](../../../crates/calc-host/src/sheet_copy.rs#L497-L517) first copies the sheet's own definitions. For each workbook name referring to the source, it then makes a local version pointing to the copy unless the sheet already has that name. This is the [intended rule for copies](../../../crates/calc-host/tests/sheet_copy.rs#L291-L335), `dc-99tlz`.

The check for an existing name uses `workbook_names_equal`. It treats `Æther` and `Aether` as different. [Defined names](../../../crates/calc-value/src/name_case.rs#L77-L96) instead expand `Æ` to `ae`, `Œ` to `oe` and `Ĳ` to `ij`. The [tests distinguish the two rules](../../../crates/calc-value/src/name_case.rs#L243-L251). [Formula lookup](../../../crates/calc-engine/src/read.rs#L595-L610) tries the local [defined-name key](../../../crates/calc-value/src/id.rs#L248-L255) first.

So the copy prepares **two writes to the same local key**. With these plain names, [both writes](../../../crates/calc-host/src/sheet_copy.rs#L780-L788) [set a formula](../../../crates/calc-doc-model/src/root.rs#L1201-L1212). The [second write](../../../crates/calc-doc-model/src/name_table.rs#L280-L295) keeps the first spelling but replaces its formula. The check for an existing local should use the same definition of equality as lookup.

[Names defined together](../../../crates/calc-host/src/names.rs#L179-L189) also use `workbook_names_equal`. This example does not test that path. The [F9](selected-name.md#f9-reads-47-instead-of-the-local-11) and [preview](previewed-argument.md#the-dialog-quotes-strasse) cases concern editing a formula, not copying a definition.

The [Excel spelling recordings](../../../crates/calc-host/tests/names.rs#L573-L598) and [local precedence recordings](../../../crates/calc-host/tests/names.rs#L1144-L1153) cover those rules separately. [Set 32](../codex-answers.md#L127-L133) confirmed that Excel preserves the local definition on this copy.

## Scope of the check

[Lean](cases/CopiedName.lean) proves a condition for adding one workbook definition to any table of local counts. To preserve every local lookup and supply the new count where absent, skip the write exactly when the lookup key is already present. The model takes the spelling comparison as input. It also proves when an initially correct count hides an overwrite until the edit.

On each build I tried eight spelling pairs in both directions, both orders of definition, before and after reopening, copying to the front or end, equal and unequal opening values and a constant or a reference for the local name. All **192** trials with `Aether`/`Æther`, `Oeuvre`/`Œuvre` or `Ijssel`/`Ĳssel` saved 94. In **96** of those the first total was 58. All **320** trials with `STRASSE`/`Straße`, `eagle`/`EAGLE`, `été`/`ÉTÉ` or identical `Æther` or `Birds` kept 58.

I checked 18,432 calculated values per build through Undo and Redo of both the copy and the edit, full calculation and reopening with a rebuild. The 512 files matched byte for byte between builds. I checked 1,536 definitions, 2,048 inputs and 3,072 formula results in each set. The two builds have the same product sources.

## Run the case

On Linux with Rust 1.94.1, Bash and jq, from the repository root. Use Lean 4.29.1 for the independent model.

```sh
bash docs/reviews/codex/cases/entry.sh copied_local_name target/copied-name-review
lean -DwarningAsError=true docs/reviews/codex/cases/CopiedName.lean
```

The [one-formula case](cases/entry.rs#L4032-L4071) uses Classic's workbook commands with default calculation settings and no random inputs. On clean isolated master `c8f390707a9b397b7e15bc3cc0ab044baae3b041` only the last comparison failed: `[11, 47, 47]` instead of `[29, 29, 29]`. The larger comparison also ran on `9433c0ba3966aa971663586f50a6db04da8a8f2a`. No browser or live Excel.
