# Which result accompanies a formula copied across a gap?

Use a fresh workbook in Excel for Windows. Record build, region, any prompt or refusal, and whether the destination holds formulas or numbers. Keep the clipboard inside this Excel instance. Record each value and formula separately, since the totals can agree.

1. In Automatic enter `=11`, `=29`, `=47` in A1:C1. Hide column B. Switch to Manual. Select A1:C1, press Alt+; and copy. Paste into blank E4:F4. Record the selected source cells and the two destination formulas and results before calculating.
2. Before F9, copy E4:F4 and paste values into E8. Press F9. Record both rows, save as XLSX and reopen. Repeat with `=53` in B1. Does the unselected cell affect either paste? As a control, use Paste Values straight from the source.
3. Start again with `=47` in both B1 and C1. Select E4:H4 for the first paste and copy all four cells for the second. Does Excel accept the repeated paste? What appears in G4:H4 before F9 and G8:H8 after reopening? Also try selecting A1 and C1 together without hiding B.
4. In a separate run with `=29` in B1, save immediately after the first paste, with recalculation before saving off. What formula, cached value and recalculation flags are stored for F4? Compare with the default setting.
5. In a fresh workbook stay in Automatic, enable iteration (100, 0.001) and use `=IF(C1=0,47,C1)` in C1. Check that C1 starts at 47. Repeat the first paste. Record F4 before and after F9, a full calculation and reopening. Compare with copying just C1 to F4 and with changing only B1 to `=53` before the copy.

[DNA Calc results](../pending-copy.md)
