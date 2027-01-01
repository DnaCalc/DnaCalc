# When does the second what-if table update?

**Waiting for Excel for Windows · 2027-01-01.** The [existing recording](../../../../crates/calc-host/tests/fixtures/engine/cw-triallink-manual/excel.json) starts with calculated tables. A direct edit to a second input and an edit before the first calculation after reopening are separate questions.

## Does an undone change affect the next calculation?

Use the two [one-row tables](../linked-trial.md#the-trial-uses-the-same-11-as-the-formula). Record H1 and H2 immediately after the first and second F9. Repeat without changing and undoing A3, then with both changes left in place. Please record the build and keep calculation Manual throughout the edits.

I expect H2 to give 58 on the first F9 because A4 feeds its formula directly. DNA Calc `6ed568973` gives 30, then 58, after the undone change. Skipping the undone change gives 58 both times. This checks the Excel timing of the [DNA Calc regression](../linked-trial.md).

## Does reopening change which calculation counts?

1. Enter 7, 11, 17 and 19 down A1:A4. Put `=A1*3+A3` in D1 and 2, 5 and 13 down C2:C4. Make C1:D4 a data table with A1 as the column input cell.
2. Put `=D3*2+A2+A4` in I1 and 3, 8 and 15 down H2:H4. Make H1:I4 a data table with A2 as the column input cell. Put `=SUM(I2:I4)` in N1 and `=I3-D3` in N2. Check N1 and N2 give 275 and 59. Switch to Manual, save and close.
3. Reopen in Manual. Change only A3 to 29. Record D3, I3, N1 and N2 after each of two presses of F9. Repeat from the original file, calculating with Ctrl+Alt+Shift+F9 **before** changing A3.

If the saved results count like calculated ones, I expect the second table to wait one calculation either way. On DNA Calc `6ed568973`, without the initial rebuild the first F9 gave 44, 115, 347 and 71. With the rebuild it gave 44, 91, 275 and 47. Both gave 44, 115, 347 and 71 on the second F9. No additional defect counted.
