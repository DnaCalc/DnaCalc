# What does a filtered-out destination keep on Paste?

Use a new worksheet in Excel for Windows. Record the build, region, selection, any refusal and the results before and after saving as XLSX. Use an ordinary range, not a table.

1. Enter `Site, Count` in A1:B1. Enter `Lake, 11`, `Lake, 13`, `Grove, 29`, `Lake, 17` in the next four rows. Add a **note** `Grove count` to B4. Leave B2 plain. Filter A1:B5 to Lake.
2. Copy B2, select B3 and press Shift+Down once. Record the selection. Paste once. Undo, Redo, save, reopen and clear the filter. What are the three counts? Does B4 still have its note? Repeat with a link to D4 in B4 and then with a different note and a link to D2 in B2 as well.
3. In a new copy without notes or links, set a Stop validation rule on B3:B5 using `=B3<=30`. Apply a pink fill with the same formula. On B2 use `=B2<=50` for both. Repeat step 2. Inspect the validation and formatting formulas and their ranges. Is B4 highlighted? Can you enter 47 there? Repeat with the B2 limit set to 20. Is 29 now invalid?
4. Compare with copying B2 into B3 and B5 individually, Fill Down on B2:B5 and Paste Values. In the saved file check the note, link, validation and formatting at B4 separately from the number.

[DNA Calc results](../filtered-rules.md)
