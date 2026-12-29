# Does a paste into another workbook see edits made after Copy?

**Waiting for Excel · 2026-12-29**

Use a new workbook with two worksheets. Run this macro twice in separate fresh workbooks. For the second run replace `Set dst = ThisWorkbook.Worksheets(2)` with `Set dst = Workbooks.Add.Worksheets(1)`. Both workbooks must already be open when Copy runs, in one Excel instance.

```vb
Sub PasteAfterEdit()
    Dim src As Worksheet, dst As Worksheet
    Set src = ThisWorkbook.Worksheets(1)
    Set dst = ThisWorkbook.Worksheets(2)
    src.Activate
    src.Range("A1").Value = 7: src.Range("A2").Value = 13
    src.Range("A1").Interior.Color = 123
    src.Range("A1:A2").Copy
    src.Range("A1").Value = 31: src.Range("A1").Interior.Color = 255
    dst.Activate
    Debug.Print Application.CutCopyMode
    dst.Paste Destination:=dst.Range("C4")
    Debug.Print dst.Range("C4").Value, dst.Range("C5").Value, dst.Range("C4").Interior.Color
End Sub
```

Record the copy mode, any error and the three destination readings. DNA Calc `851ef0fbf` reports mode 1 in both runs. Both backend requests give **31, 13, 255** on another sheet in the same workbook and **7, 13, 123** in another workbook. [The host](../../../../crates/calc-host/src/automation/copy_marks.rs#L53-L62) explicitly takes the original snapshot in the second case.

**Prediction:** both pastes use 31, 13, 255 if the copy is still active. Does Excel use the original cells across workbooks instead, or cancel Copy? The [same-sheet recording](../../../../crates/calc-host-vba/tests/fixtures/real-macros-11/excel.tsv#L239-L240) covers changes to colour and width only. It does not settle either the value edit or the change of workbook.
