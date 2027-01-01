# Do two open copies advance equally on consecutive F9 presses?

**Waiting for Excel for Windows · 2027-01-01.** [DNA Calc now combines repeated requests in both copies](../calculate-both-copies.md) when three commands arrive close together. Does Excel wait, interrupt, ignore presses or combine them equally for both copies?

1. Start with no other workbooks. In a blank workbook enable iteration, with maximum iterations 100 and maximum change 0.5. Enter `=A1+1` in A1. Save it and open two identical copies under different names in the same Excel application. Choose Manual.
2. Record the Excel build and both values. Press F9 three times, waiting for each calculation to finish. Record the change in each copy. Use changes rather than assuming what opening the files calculated.
3. Repeat with three quick separate presses, then with the other copy active. Record both values before saving. If calculation is too quick to overlap, add the same column of `=ROW()+0*RAND()` formulas in each copy, verify one isolated F9 still advances both by the same amount and repeat. Note any visible interruption or ignored key.

Separate key presses from commands the application actually accepted. If the presses never overlap, that leaves the timing question open.

## Can a sheet command displace a workbook calculation?

Use the [two-sheet example](../calculate-other-sheet.md#one-workbook-two-independent-sheets) in Manual. With Sheet1 active, press Shift+F9, F9, Shift+F9. Record the build and Sheet2 B1 before saving, first with pauses, then without. If the sheet finishes too fast, fill more rows of Sheet1 with `=ROW()` and repeat. Record any ignored or interrupted command. Does B1 still show 40, or has it reached 52? DNA Calc's step size need not apply to Excel.
