Attribute VB_Name = "AreaQuestions"
Option Explicit
' One formula or one array given to a range of several areas, and what a new control and the ribbon do beside that (dc-3zb90).
' Save a new macro workbook in a folder of its own, import this module, run AskAreas. The answers go to several-areas.tsv
' beside the workbook. No window needs an answer. The last part puts one ActiveX check box on the sheet: where ActiveX is not
' allowed it says so and goes on.
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "|"), vbCr, "^")
End Sub

Private Function Caught() As String
 If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
End Function

Private Function Held(ByVal w As Worksheet, ByVal cells As String) As String
 Dim c As Range
 For Each c In w.Range(cells)
  Held = Held & c.Address(False, False) & " " & c.Formula & "; "
 Next
End Function

Public Sub AskAreas()
 Dim w As Worksheet, r As Range, v, member, o As Object
 Open ThisWorkbook.Path & Application.PathSeparator & "several-areas.tsv" For Output As #8
 Say "version", Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 Set w = ThisWorkbook.Worksheets(1)
 On Error Resume Next
 For Each member In Array("Value", "Value2", "Formula", "FormulaLocal", "Formula2")
  For Each v In Array("C2:C3,E5:E6", "E5:E6,C2:C3", "C2:D3,C6:D7", "C2,E5", "C2:C4,C3:C5")
   w.Cells.Clear: Err.Clear
   CallByName w.Range(v), member, VbLet, "=A1+$A$1"
   Say member & " of " & v, Caught() & " " & Held(w, CStr(v))
  Next
 Next
 For Each member In Array("FormulaR1C1", "FormulaR1C1Local")
  w.Cells.Clear: Err.Clear: CallByName w.Range("C2:C3,E5:E6"), member, VbLet, "=R[-1]C[-2]+R1C1": Say member & " of C2:C3,E5:E6", Caught() & " " & Held(w, "C2:C3,E5:E6")
 Next
 w.Cells.Clear: Err.Clear: w.Range("C2:C3,E5:E6").Value = Array("=A1", "=B1"): Say "two formulas in a list", Caught() & " " & Held(w, "C2:C3,E5:E6")
 v = w.Range("H1:H2").Value: v(1, 1) = "=A1": v(2, 1) = "=B1"
 w.Cells.Clear: Err.Clear: w.Range("C2:C3,E5:E6").Value = v: Say "two formulas in a column", Caught() & " " & Held(w, "C2:C3,E5:E6")
 w.Cells.Clear: Err.Clear: w.Range("C2:D3").Value = v: Say "a column of formulas over two columns", Caught() & " " & Held(w, "C2:D3")
 w.Cells.Clear: w.Range("A1:A5").Value = 2: Err.Clear: w.Range("C2:C3").Value = "=A1:A5*2": Say "a range where one cell is meant, Value", Caught() & " " & Held(w, "C2:C3") & w.Range("C2").Formula2
 w.Cells.Clear: w.Range("A2").Select: Err.Clear: w.Range("C2:C3").Value = "=A1": Say "with another cell active", Caught() & " " & Held(w, "C2:C3")
 ' A control that code makes where the active cell stands on another sheet or far down.
 Dim n As Worksheet: Set n = ThisWorkbook.Worksheets.Add(After:=w): n.Range("D9").Select: w.Activate: w.Range("B3").Select
 Err.Clear: Set o = n.OLEObjects.Add("Forms.CheckBox.1"): Say "a control on a sheet that isn't shown", Caught() & " " & o.Left & " " & o.Top
 Err.Clear: Set o = Nothing: w.Rows(3).RowHeight = 21.6: w.Range("B4").Select: Set o = w.OLEObjects.Add("Forms.CheckBox.1"): Say "a control under a tall row", Caught() & " " & o.Left & " " & o.Top
 Say "SpecialEffect", o.Object.SpecialEffect & " " & o.Object.GroupName
 ' What For Each goes through while the loop deletes and inserts cells.
 Dim c As Range, seen As String, k As Long
 w.Cells.Clear: For k = 1 To 8: w.Cells(k, 1).Value = k: Next
 Err.Clear: seen = "": k = 0
 For Each c In w.Range("A1:A6"): k = k + 1: seen = seen & c.Address(False, False) & "=" & c.Value & " ": If k = 2 Then c.EntireRow.Delete
 If k > 20 Then Exit For
 Next
 Say "each cell, one row deleted", Caught() & " " & seen
 w.Cells.Clear: For k = 1 To 8: w.Cells(k, 1).Value = k: Next
 Err.Clear: seen = "": k = 0
 For Each c In w.Range("A1:A6").Rows: k = k + 1: seen = seen & c.Address(False, False) & " ": If k < 4 Then c.EntireRow.Delete
 If k > 20 Then Exit For
 Next
 Say "each row, three deleted", Caught() & " " & seen
 w.Cells.Clear: For k = 1 To 8: w.Cells(k, 1).Value = k: Next
 Err.Clear: seen = "": k = 0
 For Each c In w.Range("A1:A4"): k = k + 1: seen = seen & c.Address(False, False) & "=" & c.Value & " ": If k = 2 Then c.EntireRow.Insert
 If k > 20 Then Exit For
 Next
 Say "each cell, one row inserted", Caught() & " " & seen
 Err.Clear: seen = "": k = 0
 For Each c In w.Range("A1:A3"): k = k + 1: seen = seen & c.Address(False, False) & " ": If k = 2 Then w.Range("A1:A3").EntireRow.Delete
 If k > 20 Then Exit For
 Next
 Say "each cell, all rows deleted", Caught() & " " & seen
 ' CallByName with an empty name, or with the name of the default member.
 Dim kind, what, list As New Collection: list.Add "one"
 For Each kind In Array(VbGet, VbLet, VbSet, VbMethod)
  For Each what In Array("", "_Default", "Item", " ", "Nowhere")
   Err.Clear: v = Empty: v = CallByName(Application, what, kind): Say "Application, kind " & kind & " [" & what & "], no argument", Caught() & " " & TypeName(v)
   Err.Clear: v = Empty: v = CallByName(Application, what, kind, "x"): Say "Application, kind " & kind & " [" & what & "], one argument", Caught() & " " & TypeName(v)
   w.Range("A1").Value = 5: Err.Clear: v = Empty: v = CallByName(w.Range("A1"), what, kind, 7): Say "Range, kind " & kind & " [" & what & "], 7", Caught() & " " & TypeName(v) & " A1=" & w.Range("A1").Value & " A7=" & w.Range("A7").Value
   Err.Clear: v = Empty: v = CallByName(list, what, kind, 1): Say "Collection, kind " & kind & " [" & what & "], 1", Caught() & " " & TypeName(v)
  Next
 Next
 Say "end", "done"
 Close #8
End Sub
