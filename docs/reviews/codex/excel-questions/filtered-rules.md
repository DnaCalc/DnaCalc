# What does a filtered-out destination keep on Paste?

Use a new worksheet in Excel for Windows. Record the build, region, selection, any refusal and the results before and after saving as XLSX. Use an ordinary range, not a table.

1. Enter `Site, Count` in A1:B1. Enter `Lake, 11`, `Lake, 13`, `Grove, 29`, `Lake, 17` in the next four rows. Add a **note** `Grove count` to B4. Leave B2 plain. Filter A1:B5 to Lake.
2. Copy B2, select B3 and press Shift+Down once. Record the selection. Paste once. Undo, Redo, save, reopen and clear the filter. What are the three counts? Does B4 still have its note? Repeat with a link to D4 in B4 and then with a different note and a link to D2 in B2 as well.
3. In a new copy without notes or links, set a Stop validation rule on B3:B5 using `=B3<=30`. Apply a pink fill with the same formula. On B2 use `=B2<=50` for both. Repeat step 2. Inspect the validation and formatting formulas and their ranges. Is B4 highlighted? Can you enter 47 there? Repeat with the B2 limit set to 20. Is 29 now invalid?
4. Compare with copying B2 into B3 and B5 individually, Fill Down on B2:B5 and Paste Values. In the saved file check the note, link, validation and formatting at B4 separately from the number.

[DNA Calc results](../filtered-rules.md)

[Windows sets 35 and 36](../../codex-answers.md#L134-L138) confirm the ordinary Paste repair. Paste Special writes the filtered rows, including Paste Values on the ribbon.

## Does Transpose change which rows get a single formula?

Use the same sites but no notes or formatting. Put 11 in D2, `=$D$2` in B2 and literal 11 in B3:B5. Put `=SUM(B3:B5)` in E1. Filter to Lake. Copy B2 and select B3:B5 with Shift+Down from B3. Confirm the selection.

In the Ctrl+Alt+V dialog choose **All using source theme**. Record B4's formula and the sum after reopening, removing the filter and changing D2 to 47. Repeat with Transpose on, then with Formulas, plain All and ordinary Paste. Does one cell transposed have a different set of destinations? Record the build, region and any refusal. [DNA Calc comparison](../theme-rows.md)

## Does a fixed array change which rows get a formula?

Use the same sites. Put `First` and `Second` in B1:C1 and 11 in D2. Enter `=$D$2` in B2 with Ctrl+Shift+Enter and in C2 with Enter. Check that only B2 is a fixed array. Put the number 11 throughout B3:C5. Filter A1:C5 to Lake. Copy B2:C2, select B3 and press Shift+Right then Shift+Down. Record the selection. Use ordinary Ctrl+V.

Undo, redo, save as XLSX, reopen and clear the filter. Which of B4 and C4 now contain formulas? Record both numbers after changing D2 to 47. Repeat with Fill Down on B2:C5, then with both formulas entered normally. Also try B2 alone over B3:B5 with 29 in B4. Record any refusal, the Windows Excel build and region. [DNA Calc comparison](../fixed-rows.md)
