# When does the second what-if table update?

**Windows Excel 16.0.20729.20116 gave 58 on the first F9 in all three recorded sequences.** With [only A4 changed](../../../../crates/calc-host/tests/fixtures/engine/cw-triallink-pending-direct/excel.json), [A3 changed and typed back before changing A4](../../../../crates/calc-host/tests/fixtures/engine/cw-triallink-pending-through-then-direct/excel.json), or [A4 changed before A3 and both left in place](../../../../crates/calc-host/tests/fixtures/engine/cw-triallink-pending-direct-then-through/excel.json), H1 and H2 both gave 58 on both calculations. These January 1 recordings use Manual. Typing 17 again reproduced the [original DNA Calc error](../linked-trial.md) just as Undo did. Excel's recordings do not use Undo or compare the two openings below.

## What if the direct change is to a name?

Use the two [one-row tables](../linked-trial.md#the-trial-uses-the-same-11-as-the-formula). Define `Birds` as `=19` at workbook scope and put `=A2+Birds` in H1 instead of `=A2+A4`. In Manual change A3 to 29 and then change `Birds` to `=47` in Name Manager. Record H1 and H2 after each of two presses of F9. Repeat with the edits reversed and with only the name changed. Please include the Excel build and whether editing the name itself calculated either cell.

I expect H2 to match H1 because F2 and A2 are both 11 and neither H formula uses A3. On DNA Calc `0e06372fd` the first F9 gives [58 and 30](../linked-trial.md#changing-a-name-still-saves-30) in both orders, but 58 and 58 when changing only the name. The second F9 always gives 58 and 58.

## Does an undone change affect the next calculation?

Use the two [one-row tables](../linked-trial.md#the-trial-uses-the-same-11-as-the-formula). Change A3 to 29, use Undo, then change A4 to 47. Record H1 and H2 immediately after the first and second F9. Please record the build and keep calculation Manual throughout the edits.

I expect H2 to give 58 on the first F9 because A4 feeds its formula directly. DNA Calc `6ed568973` gives 30, then 58, after the undone change. Skipping the undone change gives 58 both times. This checks the Excel timing of the [DNA Calc regression](../linked-trial.md).

## Does reopening change which calculation counts?

1. Enter 7, 11, 17 and 19 down A1:A4. Put `=A1*3+A3` in D1 and 2, 5 and 13 down C2:C4. Make C1:D4 a data table with A1 as the column input cell.
2. Put `=D3*2+A2+A4` in I1 and 3, 8 and 15 down H2:H4. Make H1:I4 a data table with A2 as the column input cell. Put `=SUM(I2:I4)` in N1 and `=I3-D3` in N2. Check N1 and N2 give 275 and 59. Switch to Manual, save and close.
3. Reopen in Manual. Change only A3 to 29. Record D3, I3, N1 and N2 after each of two presses of F9. Repeat from the original file, calculating with Ctrl+Alt+Shift+F9 **before** changing A3.

If the saved results count like calculated ones, I expect the second table to wait one calculation either way. On DNA Calc `6ed568973`, without the initial rebuild the first F9 gave 44, 115, 347 and 71. With the rebuild it gave 44, 91, 275 and 47. Both gave 44, 115, 347 and 71 on the second F9. No additional defect counted.
