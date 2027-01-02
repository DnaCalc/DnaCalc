# Does a sparkline follow Shift cells up?

Use Excel for Windows. Record the build, prompts, formulas, displayed counts and **Edit Single Sparkline's Data** ranges. Repeat each variant on a fresh sheet.

1. Put 29, 29, 47 in each of A10:C10 and A11:C11. Put `=C10` in E2 and `=C11` in E3. Insert separate line sparklines in E2 and E3 for A10:C10 and A11:C11 respectively.
2. Select E2. Choose **Delete → Shift cells up**. Does Excel refuse? If it accepts, which formula and chart remain in each cell? Check Undo and Redo. Save as XLSX, reopen and set C11 to 11. Which line changes? What does E2 show? Try changing C10 instead in another copy.
3. Repeat with a save and reopen **before** Delete. Try **Insert → Shift cells down** as well, checking E4 too. Does reopening affect either decision?
4. Put a line only in E2. Save and reopen. Delete E3 with Shift cells up. Try again after clearing the sparkline in E2 with the Sparkline tab. Can either E2 or E3 still be refused because of the cleared line?

[DNA Calc results](../shift-line.md)

## Does Cut move a sparkline along with its formula?

In Excel for Windows, start with 29 in all six cells A10:C11. Enter `=C10-B10` in E2 and `=C11-B11` in E3. Insert separate line sparklines at E2 and E3 for A10:C10 and A11:C11. Record the build and any prompts. Do not move the data in A:C.

1. Cut E2 and paste in blank E4. Which cell holds the formula and which holds the line? Check the line's data range. Undo and redo the paste.
2. Cut E3 to E2 and E4 to E3. Save as XLSX and reopen. Enter 11, 47 in A10:B10 and 47, 11 in A11:B11. Leave both last points at 29. For E2 and E3, record the formula, its value and the range in **Edit Single Sparkline's Data**. Does the positive change share a cell with the rising last segment? Check again after saving and reopening.
3. Repeat with a save and reopen before the first Cut. Try dragging the cells instead of cutting and pasting. Does either change what moves?

[DNA Calc Cut results](../cut-line.md)
