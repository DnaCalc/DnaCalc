# Paste Special skips a formula with All using source theme

**All three counts show 11 after Paste Special. Change the source to 47 and the total reaches 105 instead of 141.** Classic skipped a row the filter hid. Selecting Transpose for the same single cell changes the result. If you want the formula in every row, Paste Special > Formulas worked in these tests.

## One missing formula survives reopening

1. On a new sheet enter `Site` and `Count` in A1:B1. Enter Lake, Lake, Grove and Lake in A2:A5. Put 11 in D2, `=$D$2` in B2, and the **number** 11 in B3:B5. In E1 put `=SUM(B3:B5)`.
2. Filter A1:B5 to Lake. Only row 4 disappears. Copy B2. Select B3 and press Shift+Down once. The selection is B3:B5.
3. Press Ctrl+Alt+V. Choose **All using source theme** and leave Transpose off. Accept, undo, redo and save as XLSX. Reopen and remove the filter. The sum is still 33, but B4 has no formula.
4. Change D2 to 47. Save and reopen. Repeat from the start with the other choices below.

| Choice | B3, B4, B5 after changing D2 | E1 |
|---|---|---:|
| Ordinary Paste | 47, 11, 47 | 105 |
| Paste Special > Formulas | 47, 47, 47 | 141 |
| All except borders | 47, 47, 47 | 141 |
| All using source theme, Transpose on | 47, 47, 47 | 141 |
| All using source theme, Transpose off | 47, **11**, 47 | **105** |

The two source-theme files before changing D2 differ by just **one formula marker in B4**, `<f t="shared" si="0"/>`. All the other bytes of the uncompressed parts match. In both files B2 defines the shared formula for B2:B5, and B4 stores 11. The range on B2 alone does not make B4 a formula cell.

## Classic treats the theme choice as ordinary Paste

[Windows Excel set 36](../codex-answers.md#L138) says ordinary Paste skips filtered rows and every Paste Special writes them. It explicitly notes that DNA Calc treats its dialog's plain **All** as ordinary Paste. This case chooses **All using source theme**, a [different option](../../../apps/dna-kit/src/paste_special.rs#L989-L1004). The summary does not itemize the Transpose comparison. [The exact Windows follow-up](excel-questions/filtered-rules.md#does-transpose-change-which-rows-get-a-single-formula) is separate.

The [dialog](../../../apps/dna-kit/src/paste_special.rs#L1137-L1159) sends the selected part and the Transpose flag separately. The [workbook service](../../../crates/calc-skin-host/src/batch.rs#L1644-L1662) maps both All and All using source theme to `PasteMode::All`. With [one row and no transpose](../../../crates/calc-host/src/paste.rs#L973-L980), that mode alone [leaves out filtered rows](../../../crates/calc-host/src/paste.rs#L807-L811). The host [removes those edits](../../../crates/calc-host/src/paste.rs#L1092-L1096). `AllSpecial` would retain them before applying the usual contents and formats. Check this distinction before changing ordinary Paste, whose [earlier defect](filtered-rules.md) was changing attachments on skipped rows.

## What the models predicted before the workbook runs

Reading the two choices in the workbook service suggested the fault. I supplied the filter, the formula, three starting lists and two checks. [TLC](cases/ThemeRows.tla) tried nine paste choices and seven visibility patterns. It does not run Classic.

- `Late`: with the middle row hidden and all three counts at 11, only the source-theme choice violates the Paste Special rule after the change to 47. Ordinary Paste and plain All are supposed to skip that row here.
- `Balanced`: with just the middle row visible, start with 0, 11 and `=2*$D$2`. The source-theme paste leaves 0, 47 and 94 after the edit. Their sum is **141**, the same as three correct counts. This second example uses an explicit rectangular selection.

I replayed the 189 settings in Classic and added 21 transposed source-theme controls. All 210 trials agreed with the predictions. In 18 of 21 untransposed source-theme trials the sheet missed 27 formulas. Seven looked right in every row just after pasting. One still had the right total after the edit. I checked 196 Undo and Redo pairs. The other 14 pastes changed neither the revision nor the contents. I checked 1,260 destination inputs and results in 420 files, including 864 formulas. In the model, treating the theme choice as special passed all five checks and completion in 1,323 states.

## The sum can hide 64 wrong counts

[Lean](cases/ThemeRows.lean) proves that a zero and twice the input total the same as two copies of the input, for any number of pairs. When the input is positive both members differ. Giving the second member double weight exposes the difference.

I hid 1, 2, 3, 5, 9, 16 or 32 such pairs between two visible rows. I tried both orders in each pair, then read the results at 11, 47, 1 and 29, reopening each time. All 14 untransposed source-theme trials kept every hidden pair. All 42 controls replaced them. In the largest lists at 47, all 66 counts summed to 3,102 in every trial. The weighted sum of the 64 interior counts was 6,016 or 3,008 instead of 4,512. The 224 files confirmed all 4,800 readings, including 1,088 wrong counts.

## Run the case and model

```sh
cases=docs/reviews/codex/cases
bash "$cases/filtered-rules.sh" target/theme-rows theme
lean "$cases/ThemeRows.lean"
mkdir -p target/theme-model
cp "$cases"/ThemeRows.{cfg,tla} target/theme-model/
(cd target/theme-model && tlc -workers 1 ThemeRows.tla)
```

On fresh isolated Linux builds of [10abf90b0](https://github.com/DnaCalc/DnaCalc/commit/10abf90b034915b23d7bcfaa5bf08f82cdead75f) and [31541a0e6](https://github.com/DnaCalc/DnaCalc/commit/31541a0e65f126e29eb57d2547e2ca359875ee37), the [short case](cases/filtered-rules.sh#L129-L227) failed only its last comparison, for the untransposed theme choice. The wider trials ran on `10abf90b0`, where the ordinary filtered-paste case and three existing clipboard tests passed. These are native Classic page, dialog and workbook commands, without browser input or live Excel.

TLC stops at `Late`. Replace `Late` with `Balanced` in the copied configuration for the other trace. For the alternative set `OrdinaryTheme = FALSE` and use `INVARIANTS Undo Shown Targets Late Balanced`.
