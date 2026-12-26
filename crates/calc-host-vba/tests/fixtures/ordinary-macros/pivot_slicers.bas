Dim pt As PivotTable
Sub Row5(n, v)
Dim i: For i = 0 To 4: Sheets("Data").Cells(n, i + 1).Value2 = v(i): Next
End Sub
Sub Start()
Dim o As Worksheet: Set o = Worksheets.Add(After:=Sheets("Data")): o.Name = "Out"
Sheets("Data").Cells.Clear: Row5 1, Array("Region", "Product", "Quarter", "Amount", "Day")
Row5 2, Array("East", "Nuts", "Q1", 10, 45306)
Row5 3, Array("West", "Bolts", "Q1", 20, 45337)
Row5 4, Array("East", "Bolts", "Q2", 30, 45400)
Row5 5, Array("North", "Nuts", "Q2", 40, 45672)
Row5 6, Array("West", "Nuts", "Q2", 55, 45703)
Row5 7, Array("East", "Nuts", "Q2", 7, 45310)
Row5 8, Array("South", "Bolts", "Q1", 9, 45306)
Sheets("Data").Range("E2:E8").NumberFormat = "yyyy-mm-dd"
Set pt = ActiveWorkbook.PivotCaches.Create(1, "Data!R1C1:R8C5", 8).CreatePivotTable("Out!R5C1", "PTest", , 8)
End Sub
Sub Usual()
pt.PivotFields("Region").Orientation = 1: pt.PivotFields("Quarter").Orientation = 2: pt.AddDataField pt.PivotFields("Amount")
End Sub
Sub AddSlicer(f)
ActiveWorkbook.SlicerCaches.Add2(pt, CStr(f)).Slicers.Add pt.Parent, , , , 20, 500
End Sub
Function Cache(f) As SlicerCache
Dim c As SlicerCache
For Each c In ActiveWorkbook.SlicerCaches: If c.SourceName = f Then Set Cache = c
Next
End Function
Sub Choose(f, keep)
Dim c As SlicerCache, i, n(), k: Set c = Cache(f): ReDim n(1 To c.SlicerItems.Count): k = "," & keep & ","
For i = 1 To UBound(n): If InStr(k, "," & c.SlicerItems(i).Name & ",") > 0 Then c.SlicerItems(i).Selected = True
Next
For i = 1 To UBound(n): n(i) = c.SlicerItems(i).Name: Next
For i = 1 To UBound(n): If InStr(k, "," & n(i) & ",") = 0 Then c.SlicerItems(CStr(n(i))).Selected = False
Next
End Sub
Function State() As String
Dim c As SlicerCache, i, t As PivotTable, e As Range, s
For Each c In ActiveWorkbook.SlicerCaches
 s = "": For i = 1 To c.SlicerItems.Count: s = s & " " & c.SlicerItems(i).Name & "[" & IIf(c.SlicerItems(i).Selected, "S", "") & IIf(c.SlicerItems(i).HasData, "D", "") & "]": Next
 State = State & "|" & c.Name & " " & c.SourceName & " " & c.FilterCleared & " " & c.SlicerItems.Count & ":" & s
Next
For Each t In pt.Parent.PivotTables
 s = "": For Each e In t.TableRange2.Cells: If e.Formula <> "" Then s = s & ";" & e.Address(False, False) & "=" & e.Text
 Next
 State = State & "|" & Mid(s, 2)
Next
State = Mid(State, 2)
End Function
