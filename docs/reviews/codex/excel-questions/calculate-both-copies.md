# Do two open copies advance equally on consecutive F9 presses?

**Waiting for Excel for Windows · 2027-01-01.** [DNA Calc can advance the active copy fewer times](../calculate-both-copies.md) when three commands arrive close together. Does Excel ever do that, or does it wait, interrupt, ignore presses or combine them equally for both copies?

1. Start with no other workbooks. In a blank workbook enable iteration, with maximum iterations 100 and maximum change 0.5. Enter `=A1+1` in A1. Save it and open two identical copies under different names in the same Excel application. Choose Manual.
2. Record the Excel build and both values. Press F9 three times, waiting for each calculation to finish. Record the change in each copy. Use changes rather than assuming what opening the files calculated.
3. Repeat with three quick separate presses, then with the other copy active. Record both values before saving. If calculation is too quick to overlap, add the same column of `=ROW()+0*RAND()` formulas in each copy, verify one isolated F9 still advances both by the same amount and repeat. Note any visible interruption or ignored key.

Separate key presses from commands the application actually accepted. If the presses never overlap, that leaves the timing question open.
