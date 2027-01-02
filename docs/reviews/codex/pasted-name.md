# F3 lists one cell and inserts a name that reads another

**Paste List says `été` points to A1. Choose `été` with F3 and the formula reads A2.** The list also takes a second row, replacing an existing formula. A total that showed 40 falls to 0. Undo restores 40. After Redo and an edit the file reopens with 0 instead of 76.

## Changing only the capitalization changes how many rows F3 writes

1. In a blank workbook enter 11 in Sheet1!A1 and 29 in A2. In D2 enter `=A1+A2`. In B1 enter `=SUM(D1:D2)`. Both formulas show 40.
2. Define `été` for the workbook as `=Sheet1!$A$1` and `ÉTÉ` for Sheet1 as `=Sheet1!$A$2`. Both accents are acute. Select D1, press **F3** and choose **Paste List**. Undo, then Redo.
3. In C1 type `=`, press **F3**, choose the first name and finish the formula. Repeat in C2 with the second name. Compare each result with the cell named in column E.

| Row | C: formula chosen with F3 | Result | D: pasted name | E: pasted definition as text | Value at that address |
|---|---|---:|---|---|---:|
| 1 | `=ÉTÉ` | 29 | `ÉTÉ` | `=Sheet1!$A$2` | 29 |
| 2 | `=été` | **29** | `été` | `=Sheet1!$A$1` | **11** |

Change A1 to 47. Save as XLSX, reopen and calculate again. Both names still give 29. D2 now holds text, so SUM ignores it and B1 remains **0**. The list occupies exactly the two rows offered. The error is offering the second definition as usable on this sheet. A blank destination avoids losing the formula, but the second label still leads to the wrong address.

Repeat in a new workbook with `ÉTÉ` in **both** scopes. F3 offers only the sheet name. Paste List uses one row and leaves `=A1+A2` intact. D2 and B1 follow the edit to **76**. `birds` and `BIRDS` likewise give one row. With genuinely distinct `Wren` and `Robin`, F3 offers two rows and its formulas read the two different cells as listed.

## The dialog and the worksheet compare names differently

The [workbook inventory](../../../crates/calc-skin-host/src/inventory.rs#L97-L117) supplies both definitions with their scopes. [Classic](../../../apps/dna-kit/src/dialogs/paste_name.rs#L141-L163) sorts by lowercase spelling, sheet first on a tie. It removes neighboring duplicates using ASCII letters only. [Paste List](../../../apps/dna-kit/src/dialogs/paste_name.rs#L183-L210) writes each remaining name and definition as text. [F3 in a formula](../../../apps/dna-kit/src/dialogs/paste_name.rs#L53-L62) inserts just the spelling, without a scope.

The [evaluator](../../../crates/calc-engine/src/read.rs#L591-L610) looks on the sheet first. Its [lookup key](../../../crates/calc-value/src/id.rs#L248-L256) uses [defined-name comparison](../../../crates/calc-value/src/name_case.rs#L77-L96), so either spelling selects A2. The sheet definition and the workbook definition both survive in the saved file.

Choose the visible definition by that same key before sorting labels for display. Changing only the adjacent comparison can miss `Aether` and `Æther` when other names sort between them. [Use in Formula](../../../apps/dna-kit/src/command_bar.rs#L268-L271) and the [Apply Names dialog](../../../apps/dna-kit/src/dialogs/apply_names.rs#L66-L78) share this list. The [Apply Names rewrite](applied-name.md) has its own checks. This case does not use that command. [Excel's F3 choices](../codex-answers.md#L127-L133) agree with the repaired list.

## Each duplicate takes one more row

[Lean](cases/PastedName.lean) compares two decisions for each pair: does a sheet formula treat the spellings as one name, and does the list omit the workbook definition? For independent pairs, provided no distinct names are merged, every missed match adds one row. The proof takes the comparisons as inputs. It does not implement Unicode lookup or prove the Rust code correct.

I tried every subset of six spelling changes: `été`/`ÉTÉ`, `Straße`/`STRASSE`, `Æther`/`Aether`, `Œuvre`/`Oeuvre`, `Ĳssel`/`Ijssel` and `Sigmaς`/`Sigmaσ`. The other two pairs were `finch`/`FINCH` and `Wren`/`Robin`. Each sheet had nine usable names. I reversed the two scopes and definition order together and tried the command both on a new workbook and after reopening. Half started with equal counts. I compared each offered spelling as a formula with its row in Paste List. D10:D15 each held `=A1+A2`, with their sum in B1.

In 256 trials Paste List wrote 9 to 15 rows. **252 totals fell**. Of 3,072 pasted rows, 768 named a different cell from the one the formula read. In 384 of those rows the counts agreed until A1 changed. The 768 extra rows replaced 768 formulas. All 24,320 calculated readings across eight states per workbook agreed with the predicted choices and totals, including Undo and Redo of both changes. I checked 4,096 definitions, 512 inputs, 6,144 literal entries and 4,096 formulas and results in the saved files.

## Run the two-spelling comparison

From the repository root on Linux with Rust 1.94.1, Bash and jq. The [native Classic case](cases/pasted-name.sh) uses the page and workbook service. The identical-spelling control runs first. The differing spelling fails the final comparison after reopening. Lean 4.29.1 separately prints the 64 patterns, usable names, list lengths, extra rows and totals with A1 set to 11, 29 and 47.

```sh
bash docs/reviews/codex/cases/pasted-name.sh target/paste-name-review
lean -DwarningAsError=true docs/reviews/codex/cases/PastedName.lean
```

Reproduced on clean isolated `fc47beb6d4aba291f16d9c6b1830bf89168d6e58` and on the earlier build `c8f390707a9b397b7e15bc3cc0ab044baae3b041`. The counts above are per build. All 256 pairs of XLSX files matched part for part. Both existing Paste Name dialog tests passed on the clean build. I used Classic's native Linux page and workbook service, without physical keys, a browser or live Excel.
