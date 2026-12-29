# Can RemoveSubtotal delete an original sale because a formula starts with SUBTOTAL?

**Waiting for Excel · 2026-12-29**

Run on a blank sheet with automatic calculation. Repeat on a fresh blank sheet with the formula changed to `=(SUBTOTAL(9,B3))*2`. Both runs start with an ordinary list and use the Subtotal command before removing its summaries.

```vb
Sub RemoveGroups()
    Range("A1:C1").Value = Array("Area", "Sold", "Double")
    Range("A2:B2").Value = Array("East", 7)
    Range("A3:B3").Value = Array("East", 11)
    Range("A4:B4").Value = Array("West", 23)
    Range("A1:C4").Subtotal 1, xlSum, Array(2), True, False, True
    Range("C3").Formula = "=SUBTOTAL(9,B3)*2"
    Range("G3").Value = "note"
    Range("G1").Formula = "=B3"
    Debug.Print Range("B7").Text, Range("C3").Text, Range("C3").Formula
    Range("A1:C7").RemoveSubtotal
    Debug.Print Range("B3").Text, Range("G1").Text, Range("G3").Text
End Sub
```

**Prediction:** both keep the East sale, its reader and the note: `11, 11, note`. Row 3 was a detail row, and the command never inserted it. Does Excel remove it in one or both cases? Record the formula as stored before removal, in case Excel changes its spelling.

In DNA Calc `851ef0fbf` both macros first read 41 and 22. With the plain prefix, the entire row disappears: B3 becomes 23, G1 shows `#REF!`, G3 is empty. With parentheses the three readings are `11, 11, note`. Both backend requests agree. [The row selection](../../../../crates/calc-host/src/subtotals.rs#L64-L82) looks for a text prefix. [Microsoft's method description](https://learn.microsoft.com/en-us/office/vba/api/excel.range.removesubtotal) does not specify which rows qualify. No defect counted yet.
