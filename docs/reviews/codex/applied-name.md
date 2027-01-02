# Apply Names can make a formula stop reading its cell

**A total of 40 changes to 58 when you choose Apply Names.** After you change the count in A1 from 11 to 47, the total should be 76. It stays at 58, even after saving, reopening and calculating again. The command has replaced the reference with a name that means something else at that point in the formula.

## A local name takes the place of A1

1. In a new workbook put 11 in Sheet1!A1. Define `Birds` for the workbook with **Refers to** `=Sheet1!$A$1`.
2. Enter the four formulas below. Select just B1. Choose **Formulas > Define Name > Apply Names** in Classic and accept the defaults. With one cell selected, Classic applies the command to the whole sheet.
3. Undo restores the four original formulas. Redo, change A1 to 47, save as XLSX, reopen and run Calculate Full.

| Cell | Original formula | Before | After Apply Names | Reopened with A1 = 47 |
|---|---|---:|---:|---:|
| B1 | `=A1` | 11 | 11 | 47 |
| C1 | `=LET(Birds,29,A1+Birds)` | 40 | **58** | **58** |
| D1 | `=LAMBDA(Birds,A1+Birds)(29)` | 40 | **58** | **58** |
| E1 | `=LET(Nests,29,A1+Nests)` | 40 | 40 | 76 |

C1 becomes `=LET(Birds,29,Birds+Birds)`. Both terms now mean the local 29. D1 makes the same change inside LAMBDA. E1 becomes `=LET(Nests,29,Birds+Nests)`. Here the new `Birds` still means A1. Changing only the local name distinguishes the two results.

Even `=LET(Birds,29,A1)` changes from 11 to 29. In `=SUM(MAP({7;13},LAMBDA(Birds,A1+Birds)))` the total falls from 42 to 40. By contrast `=LET(Birds,A1,Birds+1)` keeps working: the new name in the value being assigned still reads A1. It gives 12 and then 48.

## A plain reference can also change

In a separate workbook enter 11 in A1 and 7 in A2. Define workbook names `Aether` for `=Sheet1!$A$1` and `Nests` for `=Sheet1!$A$2`. Define `Æther` on Sheet1 as `=29`. Its first letter is `Æ` (U+00C6). Enter `=A1`, `=A2`, `=A1+A2` and `=Æther` in B1:E1. Repeat the command with B1 selected.

`=A1` becomes `=Aether`, which reads the sheet's 29. The sum becomes `=Aether+Nests` and gives **36 instead of 18**. After editing A1 to 47, the file reopens with **29 instead of 47** and **36 instead of 54**. The saved definitions are intact. With `Æther` in both scopes the command leaves A1 alone, replaces A2 with `Nests` and the sum follows the edit to 54.

## The name must still refer to the same cells

The [command](../../../crates/calc-skin/src/workbook.rs#L2053-L2055) replaces a reference with a name for its cells. The [dialog](../../../apps/dna-kit/src/dialogs/apply_names.rs#L66-L78) selects every name by default and [expands a single selection](../../../apps/dna-kit/src/dialogs/apply_names.rs#L91-L111). The [workbook](../../../crates/calc-skin-host/src/batch.rs#L1746-L1760) commits the rewritten formulas. Two separate checks matter:

- Inside a formula, the [rewriter](../../../crates/calc-fml/src/reference/apply_names.rs#L80-L102) finds a name by address and inserts it without checking which local names are visible there. [Calculation](../../../crates/calc-fml/src/eval/compile.rs#L818-L825) uses the innermost matching local. The [formula editor](../../../crates/calc-fml/src/assist.rs#L757-L870) already distinguishes a LET value from its body. Check each replacement at its own position using the [parameter comparison](../../../crates/calc-fml/src/eval/compile.rs#L2806-L2808). A whole-formula ban would also skip valid replacements.
- On the sheet, the [host](../../../crates/calc-host/src/apply_names.rs#L38-L55) intends to exclude hidden workbook names. It [compares workbook identifiers](../../../crates/calc-host/src/apply_names.rs#L9-L11), whereas [defined names](../../../crates/calc-value/src/name_case.rs#L77-L96) also equate `Æ` with `ae`, `Œ` with `oe` and `Ĳ` with `ij`. Use the same comparison as [sheet-first lookup](../../../crates/calc-engine/src/read.rs#L595-L610). This comparison differs from the one for LET and LAMBDA parameters.

Leaving a reference unchanged where the replacement would read something else preserves both totals. The [existing command test](../../../crates/calc-skin-host/tests/workbook.rs#L12932-L12958) covers absolute and relative references without competing names. [Copy Sheet](copied-local-name.md) changes a definition. [F9](selected-name.md) substitutes a value into a draft. Neither command is needed here. [Excel's behavior on these examples](excel-questions/applied-name.md) remains open.

## Equal opening values hide the error

[Lean](cases/ApplyNames.lean) starts with A1. Each layer adds another A1 outside a call. Inside that call the earlier expression is in a LET or LAMBDA body with the same name, a LET body with a different name, a LET value or a LAMBDA argument. Lean proves for any number of layers that an increase in A1 contributes once for each reference still outside a matching local scope. The proof concerns this family of sums, not the implementation.

For one to three layers Lean generated all 155 orders. In each of 16 workbooks I applied the command to one column and kept a second column unchanged. I varied `A1` versus `$A$1` with **Ignore Relative/Absolute** off for the latter, workbook versus sheet scope, reopening first and A1 starting at 11 or 29. After changing A1 to 47, **1,856 of 2,480 rewritten sums** disagreed with the untouched column. In **928** the two had agreed immediately after the command. All 39,680 readings matched the model or the direct sum across eight states including Undo and Redo of both edits. I checked 9,920 formulas and results in 32 files, including which names were saved as local parameters.

For the plain reference I tried eight spelling pairs in both directions, both definition orders, both opening counts and reopening first or not. All 48 trials with `Aether`/`Æther`, `Oeuvre`/`Œuvre` or `Ijssel`/`Ĳssel` saved the wrong number. In 24 it looked right until the edit. All 80 with `STRASSE`/`Straße`, `eagle`/`EAGLE`, `été`/`ÉTÉ` or identical `Æther` or `Birds` kept the reference. I checked 5,120 readings and all 384 definitions, 256 inputs and 640 formula results in 128 files.

## Run the two cases separately

From the repository root on Linux with Rust 1.94.1, Bash and jq. Lean 4.29.1 runs the model separately. Each [Classic test](cases/applied-name.sh) opens a new workbook, invokes the dialog, checks Undo and Redo and reopens the saved copy. Each fails only the last comparison of calculated results.

```sh
bash docs/reviews/codex/cases/applied-name.sh target/apply-review applied_name
bash docs/reviews/codex/cases/applied-name.sh target/apply-review applied_sheet_name
lean -DwarningAsError=true docs/reviews/codex/cases/ApplyNames.lean
```

Reproduced on clean isolated master `4f0116bda16553c6ce937d0de9f1cb0d3ecc2d67` and with the earlier `9433c0ba3966aa971663586f50a6db04da8a8f2a` build. The product sources are identical. Counts above are per build. All 160 pairs of files matched part for part. I ran Classic's native page and workbook service, without a browser or live Excel.
