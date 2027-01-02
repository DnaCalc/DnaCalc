# Does Fill Right change a filtered-out sparkline?

Use Excel for Windows. Record the build, region, any prompts and whether Undo becomes available for the fill. Check the data range with **Edit Single Sparkline's Data** and the saved worksheet XML, not just the displayed points.

1. In A1:C4 enter the headings Site, Before, After and the rows `Lake, 11, 11`, `Hill, 22, 22`, `Lake, 13, 13`. Put `=SUM(C2:C4)` in D1. Enter 29, 29, 47 in J9:L9. Insert a line sparkline in C3 for J9:L9. Does C3 still contain 22?
2. Filter to Lake. Select B2:C4 and press Ctrl+R. Save, reopen and clear the filter. Does C3 still have its line? If Undo is available right after the fill, check Undo and Redo in a second copy.
3. Repeat from the start with 29, 29, 29, 47 in E9:H9 and another line in B3 for E9:G9. Does C3 read J9:L9 or F9:H9? Change L9 to 11, save and reopen. What are the points, the count and D1?
4. Compare with filling B2:C2 and B4:C4 separately. Also try C2 and C4 starting at 21 and 23, so the fill changes visible numbers. Do the visible changes affect the hidden line?

The existing recording covers cell contents. [DNA Calc results](../filter-line.md)
