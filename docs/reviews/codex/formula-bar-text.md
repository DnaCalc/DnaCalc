# FORMULATEXT gives `[0]` where the Formula Bar shows the file name

**A worksheet check against the displayed formula returns 0 instead of 47.** The count itself is right. The text that FORMULATEXT supplies to the check is not. One sheet and one workbook name suffice. No [conflicting tab](bar-name.md) or Formula Bar edit is needed.

## Compare two references to the same count

1. Open `Birds.xlsx` with just Sheet1. Enter 11 in A1. Define `Robins` for the workbook as `=Sheet1!$A$1`.
2. Enter `=Robins` in B1 and `=Sheet1!Robins` in B2. Both give 11. Select each and copy down what the Formula Bar shows. B2 now shows `=Birds.xlsx!Robins`.
3. Enter `=FORMULATEXT(B1)` in C1 and `=FORMULATEXT(B2)` in C2. In D1 enter `=IF(EXACT(C1,"=Robins"),B1,0)`. In D2 enter `=IF(EXACT(C2,"=Birds.xlsx!Robins"),B2,0)`.
4. Change A1 to 47. Undo, Redo, save, reopen and recalculate in full.

| Reference | Formula Bar | FORMULATEXT | Initial check | Reopened check |
|---|---|---|---:|---:|
| B1 | `=Robins` | `=Robins` | 11 | 47 |
| B2 | `=Birds.xlsx!Robins` | `=[0]!Robins` | **0** | **0** |

Both B cells returned 11 after Undo and 47 after Redo and reopening. The second check stayed zero. The [case](cases/entry.rs#L4373-L4431) uses the actual displayed text to construct each check, so it does not require a particular choice of quotation marks or file spelling.

## The two display paths differ

[Microsoft's FORMULATEXT documentation](https://support.microsoft.com/en-us/excel/functions/formulatext-function) says the function returns what the formula bar displays for the selected cell. [Excel set 33](excel-questions/formula-bar-text.md) confirms the file name. In the [repaired version](https://github.com/DnaCalc/DnaCalc/commit/3dd721a4e6e35b043a2deb0006b4159fa5cc3fef) DNA Calc deliberately shows different text for editing when the tab and workbook names conflict. FORMULATEXT still returns Excel's text.

The [Formula Bar](../../../crates/calc-host/src/shown.rs#L25-L35) [uses the file name](../../../crates/calc-host/src/shown.rs#L61-L70) when showing `[0]!`. The [worksheet function](../../../crates/calc-engine/src/read.rs#L3385-L3417) formats the formula without that step. Use the same [conversion of workbook names](../../../crates/calc-fml/src/reference/written.rs#L139-L158) for both displays. Keep `[0]` in the stored formula. It identifies the correct name.

The [three-file-name replay](bar-name.md#three-commands-redirect-the-reference) compared text in 11,520 states. The two displays differed in all 10,320 states where B1 read the workbook name. They agreed in the other 1,200, where B1 had switched to a tab. The saved result of FORMULATEXT contained `[0]` in 3,960 of 4,320 files. A match in that experiment did not imply the right count.

## Run the case

From the repository root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/entry.sh formula_bar_text target/formula-bar-text-review
```

On `c3ee34ece2141cf66a05fb1ac777f22a14202f32` both displays used `=Sheet1!Robins` and both checks passed. After the [workbook name change](https://github.com/DnaCalc/DnaCalc/commit/192a08957cbc3cdc72faffa3c57ba15bc7290b41), only the last comparison failed on clean isolated `468eeaaf3d6a228e609e60fd42408d49418fc0f4` and `90d6aacda52bc88fe7310778f35fcbe53fb767bf` with unchanged libraries. These were native Linux runs without a browser or live Excel.
