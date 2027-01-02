# Does a sparkline follow Shift cells up?

Use Excel for Windows. Record the build, prompts, formulas, displayed counts and **Edit Single Sparkline's Data** ranges. Repeat each variant on a fresh sheet.

1. Put 29, 29, 47 in each of A10:C10 and A11:C11. Put `=C10` in E2 and `=C11` in E3. Insert separate line sparklines in E2 and E3 for A10:C10 and A11:C11 respectively.
2. Select E2. Choose **Delete → Shift cells up**. Does Excel refuse? If it accepts, which formula and chart remain in each cell? Check Undo and Redo. Save as XLSX, reopen and set C11 to 11. Which line changes? What does E2 show? Try changing C10 instead in another copy.
3. Repeat with a save and reopen **before** Delete. Try **Insert → Shift cells down** as well, checking E4 too. Does reopening affect either decision?
4. Put a line only in E2. Save and reopen. Delete E3 with Shift cells up. Try again after clearing the sparkline in E2 with the Sparkline tab. Can either E2 or E3 still be refused because of the cleared line?

[DNA Calc results](../shift-line.md)
