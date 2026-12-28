Attribute VB_Name = "RealQuestions3"
Option Explicit
' What plain numbers a cell's format takes (dc-3zb90): macros write Interior.Pattern = 0 and the like. Save a new macro
' workbook in a folder of its own, import this module, run AskReal3. The answers go to real-macros-3.tsv beside the
' workbook. No window needs an answer.
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "|"), vbCr, "^")
End Sub
Private Function Caught() As String
 If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
End Function
Private Sub Puts(ByVal what As String, ByVal target As Object, ByVal member As String, ByVal values As Variant)
 Dim v
 For Each v In values
  On Error Resume Next
  Err.Clear: CallByName target, member, VbLet, v
  Dim told As String: told = Caught()
  Err.Clear: told = told & " now " & Shown(CallByName(target, member, VbGet))
  If Err.Number <> 0 Then told = told & " read " & Caught()
  Say what & "." & member & " = " & TypeName(v) & " " & v, told
 Next
End Sub
Private Function Shown(ByVal v As Variant) As String
 If IsNull(v) Then Shown = "Null" Else Shown = TypeName(v) & " " & v
End Function
Private Function Codes(ByVal text As String) As String
 Dim i As Long
 For i = 1 To Len(text)
  If AscW(Mid$(text, i, 1)) < 0 Then Codes = Codes & "{" & Hex$(AscW(Mid$(text, i, 1)) And &HFFFF&) & "}" Else Codes = Codes & Mid$(text, i, 1)
 Next i
End Function
Public Sub AskReal3()
 Dim w As Worksheet, c As Range, v, told As String
 Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-3.tsv" For Output As #8
 Say "version", Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 Set w = ThisWorkbook.Worksheets(1): Set c = w.Range("B2")
 Puts "Interior", c.Interior, "Pattern", Array(1, 0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, -4142, -4105, -4124, 4000, 4001, "1", True)
 Puts "Interior", c.Interior, "ColorIndex", Array(0, 1, 56, 57, -4142, -4105, -1, "3", 3.4)
 Puts "Interior", c.Interior, "Color", Array(0, 16777215, 16777216, -1, "255", 255.6, -4142)
 Puts "Interior", c.Interior, "ThemeColor", Array(0, 1, 12, 13)
 Puts "Interior", c.Interior, "TintAndShade", Array(0, 1, 1.5, -1, "0.5")
 Puts "Font", c.Font, "Underline", Array(0, 1, 2, 3, 4, 5, -4142, -4119, True, False)
 Puts "Font", c.Font, "Size", Array(0, 1, 8.25, 409, 410, "12", 10.3)
 Puts "Font", c.Font, "ColorIndex", Array(0, 1, 56, 57, -4105, -4142)
 Puts "Font", c.Font, "Bold", Array(1, 0, -1, "True", 2)
 Puts "Range", c, "HorizontalAlignment", Array(0, 1, 2, 3, 4, 5, 6, 7, 8, -4108, -4131, -4152, -4130, -4117)
 Puts "Range", c, "VerticalAlignment", Array(0, 1, 2, 3, 4, 5, -4108, -4160, -4107, -4130, -4117)
 Puts "Range", c, "Orientation", Array(0, 90, -90, 91, 255, -4128, -4166, -4171, -4170, 45.4)
 Puts "Range", c, "IndentLevel", Array(0, 1, 15, 16, 250, 251, -1, 1.6)
 Puts "Range", c, "WrapText", Array(1, 0, "True", -1)
 Puts "Range", c, "ReadingOrder", Array(0, 1, 2, -5002, -5003, -5004)
 Puts "Range", c, "NumberFormat", Array(0, 1, 0.5, "", "0", True, "nonsense[", "0;0;0;0;0")
 Puts "Range", c, "RowHeight", Array(0, 409, 409.5, 410, "20", 20.13)
 Puts "Range", c, "ColumnWidth", Array(0, 255, 256, "10", 10.13)
 Puts "Border", c.Borders(9), "LineStyle", Array(0, 1, 2, 4, 5, 13, -4115, -4118, -4119, -4142, True, False, "1")
 Puts "Border", c.Borders(9), "Weight", Array(0, 1, 2, 3, 4, -4138, "2")
 Puts "Border", c.Borders(9), "ColorIndex", Array(0, 1, 56, 57, -4105, -4142)
 Puts "Borders", c.Borders, "LineStyle", Array(1, 0, -4142, xlDouble)
 Puts "Borders", c.Borders, "Weight", Array(1, 2, 0)
 ' Addresses with the wide signs of East Asian keyboards.
 For Each v In Array("A1" & ChrW(&HFF1A) & "B2", ChrW(&HFF21) & ChrW(&HFF11), "A1" & ChrW(&HFF0C) & "B2", "$A$1 : $B$2", "A1 B2", " A1", "A1:")
  On Error Resume Next
  Err.Clear: told = "": told = w.Range(v).Address
  Say "address " & Codes(v), told & " " & Caught()
 Next v
 ' Formulas in row and column notation given to the properties for the other one.
 Dim member As Variant
 w.Range("A1:E9").Clear: w.Range("A1:B9").Value = 3
 For Each v In Array("=RC[-1]*2", "=R1C1", "=SUM(R[-2]C[-1]:R[-1]C[-1])", "=RC[-1]+A1", "=A1+RC[-1]", "=R[1]C", "=RC", "=R", "=C", "=IF(RC[-1]="""","""",RC[-1])", "=SUM(R1C1:R2C2,A1:B2)", "=nothere+RC[-1]", "=A1*2", "=$A1")
  For Each member In Array("Value", "Value2", "Formula", "Formula2", "FormulaLocal", "FormulaR1C1")
   On Error Resume Next
   w.Range("C5").ClearContents
   Err.Clear: CallByName w.Range("C5"), member, VbLet, v
   Say member & " " & v, Caught() & " " & w.Range("C5").Formula & " " & w.Range("C5").Text
  Next member
 Next v
 Err.Clear: w.Range("C5:C6").Value = Array("=RC[-1]*2", "=R1C1"): Say "Value of two cells", Caught() & " " & w.Range("C5").Formula & " " & w.Range("C6").Formula
 Err.Clear: w.Range("D5:D6").Value = "=RC[-1]*2": Say "Value of a range", Caught() & " " & w.Range("D5").Formula & " " & w.Range("D6").Formula
 Err.Clear: w.Range("E5").FormulaArray = "=SUM(RC[-3]:RC[-1])": Say "FormulaArray", Caught() & " " & w.Range("E5").Formula
 Err.Clear: ThisWorkbook.Names.Add "beside", "=RC[-1]": Say "Names.Add RefersTo", Caught() & " " & ThisWorkbook.Names("beside").RefersTo
 Err.Clear: w.Range("E6").Validation.Add xlValidateCustom, , , "=RC[-1]>1": Say "Validation.Add", Caught() & " " & w.Range("E6").Validation.Formula1
 Err.Clear: w.Range("E7").FormatConditions.Add xlExpression, , "=RC[-1]>1": Say "FormatConditions.Add", Caught() & " " & w.Range("E7").FormatConditions(1).Formula1
 Err.Clear: told = "": told = Application.Evaluate("=R1C1"): Say "Evaluate", told & " " & Caught()
 ThisWorkbook.Names("beside").Delete: w.Range("A1:E9").Clear: w.Range("E6:E7").Validation.Delete
 ' Several objects of a sheet by a list of names.
 Dim several As Object, i As Long
 For i = 1 To 3: w.CheckBoxes.Add(10, 30 * i, 80, 20).Name = "cb" & i: Next i
 w.TextBoxes.Add(200, 10, 40, 20).Name = "tb1": w.TextBoxes.Add(200, 50, 40, 20).Name = "tb2"
 For Each v In Array("cb1,cb3", "cb2", "cb1,nothere", "cb1,cb1", "CB3,cb1")
  On Error Resume Next
  Set several = Nothing: Err.Clear: Set several = w.CheckBoxes(Split(v, ","))
  Say "CheckBoxes(" & v & ")", TypeName(several) & " " & Caught()
  Err.Clear: told = "": told = several.Count & " " & several(1).Name: Say "CheckBoxes(" & v & ") Count", told & " " & Caught()
  Err.Clear: told = "": told = TypeName(several.Parent): Say "CheckBoxes(" & v & ") Parent", told & " " & Caught()
  Err.Clear: several.Value = xlOn: Say "CheckBoxes(" & v & ") Value", Caught() & " " & w.CheckBoxes(1).Value & " " & w.CheckBoxes(2).Value & " " & w.CheckBoxes(3).Value
  w.CheckBoxes.Value = xlOff
 Next v
 Err.Clear: Set several = w.DrawingObjects(Array("cb1", "tb2")): Say "DrawingObjects(names)", TypeName(several) & " " & Caught() & " " & several.Count
 Err.Clear: Set several = w.DrawingObjects(Array(1, 4)): Say "DrawingObjects(numbers)", TypeName(several) & " " & Caught() & " " & several.Count
 Err.Clear: Set several = w.TextBoxes(Array("tb1", "tb2")): Say "TextBoxes(names)", TypeName(several) & " " & Caught() & " " & several.Count
 Err.Clear: w.CheckBoxes(Array("tb1")).Visible = False: Say "CheckBoxes of a text box", Caught()
 w.DrawingObjects.Delete
 ' A sort key of another sheet than the filter's: recorded macros write Key:=Range("C1") with no sheet.
 Dim other As Worksheet, way: Set other = ThisWorkbook.Worksheets.Add(After:=w)
 For Each way In Array("filter", "sort", "Range.Sort")
  other.Cells.Clear: other.Range("A1:C4").Formula = "=IF(ROW()=1,""h""&COLUMN(),MOD(ROW()*7,5)*COLUMN())"
  other.Range("A1:C4").Value = other.Range("A1:C4").Value
  If Not other.AutoFilterMode Then other.Range("A1:C4").AutoFilter
  w.Activate
  On Error Resume Next
  Err.Clear
  If way = "filter" Then
   other.AutoFilter.Sort.SortFields.Clear: other.AutoFilter.Sort.SortFields.Add Key:=Range("C1"), Order:=xlDescending
   Say way & " add", Caught(): Err.Clear
   other.AutoFilter.Sort.Header = xlYes: other.AutoFilter.Sort.Apply
  ElseIf way = "sort" Then
   other.Sort.SortFields.Clear: other.Sort.SortFields.Add Key:=Range("C1"), Order:=xlDescending
   Say way & " add", Caught(): Err.Clear
   other.Sort.SetRange other.Range("A1:C4"): other.Sort.Header = xlYes: other.Sort.Apply
  Else
   other.Range("A1:C4").Sort Key1:=Range("C1"), Order1:=xlDescending, Header:=xlYes
  End If
  Say way & " with another sheet's key", Caught() & " " & other.Range("C2").Value & " " & other.Range("C3").Value & " " & other.Range("C4").Value
 Next way
 ' Whether UserInterfaceOnly goes along with a copied sheet: a macro protects, copies and clears cells of the copy.
 Dim book As Workbook, copied As Worksheet
 other.AutoFilterMode = False: other.Range("A2:A3").Locked = False: other.Range("B2").Validation.Delete
 other.Range("A2:B3").Validation.Add xlValidateList, , , "1,2,3"
 For Each way In Array("same workbook", "new workbook")
  On Error Resume Next
  other.Protect UserInterfaceOnly:=True
  If way = "same workbook" Then other.Copy After:=other Else other.Copy
  Set copied = ActiveSheet: Set book = ActiveWorkbook
  Say way & " UserInterfaceOnly", copied.ProtectContents & " " & copied.ProtectionMode & " original " & other.ProtectionMode
  Err.Clear: copied.Range("B3").Value = 5: Say way & " locked cell", Caught() & " " & copied.Range("B3").Value
  Err.Clear: copied.Range("A2").Clear: Say way & " unlocked cell Clear", Caught() & " " & copied.Range("A2").Value
  Err.Clear: copied.Range("A3").ClearContents: Say way & " unlocked cell ClearContents", Caught() & " " & copied.Range("A3").Value
  Err.Clear: copied.Range("A2:B2").Clear: Say way & " both Clear", Caught() & " " & copied.Range("B2").Value
  Application.DisplayAlerts = False
  If way = "same workbook" Then copied.Delete Else book.Close False
  other.Unprotect
 Next way
 ' How form controls follow their cells.
 Dim placed As Worksheet, box As Object
 Set placed = ThisWorkbook.Worksheets.Add: placed.Rows("1:30").RowHeight = 15
 For Each v In Array(0, 1, 2, 4, 5, 6, 7, 8, 9)
  On Error Resume Next
  Set box = Nothing: Err.Clear: Set box = placed.Shapes.AddFormControl(v, 20, 30, 80, 20)
  Say "Placement of a new form control " & v, box.Placement & " " & Caught()
  box.Delete
 Next v
 For Each v In Array(1, 2, 3)
  Set box = placed.Shapes.AddFormControl(0, 20, 30, 80, 20)
  Err.Clear: box.Placement = v: Say "Placement = " & v, Caught() & " " & box.Placement
  placed.Rows(2).RowHeight = 60: told = box.Top & " " & box.Height
  placed.Rows(1).Insert: told = told & "|" & box.Top & " " & box.Height
  placed.Rows(5).Insert: told = told & "|" & box.Top & " " & box.Height
  placed.Rows(5).RowHeight = 30: told = told & "|" & box.Top & " " & box.Height
  placed.Rows(4).Hidden = True: told = told & "|" & box.Top & " " & box.Height
  placed.Rows(4).Hidden = False: told = told & "|" & box.Top & " " & box.Height
  placed.Rows(4).Delete: told = told & "|" & box.Top & " " & box.Height
  placed.Rows("1:8").Delete: told = told & "|" & placed.Shapes.Count & " " & box.Top & " " & box.Height
  Say "Placement " & v & " while rows change", told
  Err.Clear: box.Delete: placed.Rows("1:30").RowHeight = 15
 Next v
 Application.DisplayAlerts = False: placed.Delete
 ' Range.AutoFilter on cells within a table.
 Dim listed As Worksheet, held As ListObject
 Set listed = ThisWorkbook.Worksheets.Add
 listed.Range("B2:D6").Value = Evaluate("{""a"",""b"",""c"";1,4,7;2,5,8;3,6,9;1,2,3}")
 Set held = listed.ListObjects.Add(1, listed.Range("B2:D6"), , 1): held.Name = "Held"
 For Each v In Array("Held", "B3:B4", "C3:D6", "C4", "B2:D2", "C2:C6", "A1:D6", "B2:E6")
  On Error Resume Next
  If Not held.ShowAutoFilter Then held.ShowAutoFilter = True
  held.AutoFilter.ShowAllData
  Err.Clear: listed.Range(v).AutoFilter Field:=2, Criteria1:=">4"
  told = Caught() & " rows " & listed.Rows(3).Hidden & listed.Rows(4).Hidden & listed.Rows(5).Hidden & listed.Rows(6).Hidden
  told = told & " on " & held.AutoFilter.Filters(1).On & held.AutoFilter.Filters(2).On & held.AutoFilter.Filters(3).On & " sheet " & listed.AutoFilterMode
  Say "Field 2 of " & v, told
  If listed.AutoFilterMode Then listed.AutoFilterMode = False
  Err.Clear: listed.Range(v).AutoFilter: Say "AutoFilter of " & v, Caught() & " table " & held.ShowAutoFilter & " sheet " & listed.AutoFilterMode & " hidden " & listed.Rows(3).Hidden
  If listed.AutoFilterMode Then listed.AutoFilterMode = False
 Next v
 Application.DisplayAlerts = False: listed.Delete
 ' Toolbars and the assistant of old versions. Nothing of the ribbon is changed.
 Dim old As Object
 On Error Resume Next
 Err.Clear: told = "": told = Application.Toolbars.Count: Say "Toolbars.Count", told & " " & Caught()
 For Each v In Array(1, 2, "Standard", "Formatting", "Nowhere")
  Err.Clear: Set old = Nothing: Set old = Application.Toolbars(v): Say "Toolbars(" & v & ")", TypeName(old) & " " & Caught()
  Err.Clear: told = "": told = old.Name & " " & old.Visible & " " & old.BuiltIn & " " & old.Position: Say "Toolbars(" & v & ") facts", told & " " & Caught()
  Err.Clear: old.Visible = True: Say "Toolbars(" & v & ").Visible = True", Caught() & " " & old.Visible
  Err.Clear: old.Visible = False: Say "Toolbars(" & v & ").Visible = False", Caught() & " " & old.Visible
 Next v
 Err.Clear: Set old = Nothing: Set old = CallByName(Application, "Assistant", VbGet): Say "Assistant", TypeName(old) & " " & Caught()
 Err.Clear: told = "": told = old.Visible: Say "Assistant.Visible", told & " " & Caught()
 Err.Clear: old.Visible = False: Say "Assistant.Visible = False", Caught()
 Err.Clear: old.On = False: Say "Assistant.On = False", Caught()
 ' Whether a macro may select a locked cell where the person may not.
 Dim limit
 other.Activate: other.Cells.Locked = True: other.Range("A2").Locked = False
 For Each limit In Array(xlNoRestrictions, xlUnlockedCells, xlNoSelection)
  On Error Resume Next
  other.EnableSelection = limit: other.Protect: other.Range("A2").Select
  Say "EnableSelection " & limit, other.EnableSelection & " at " & ActiveCell.Address(0, 0)
  Err.Clear: other.Range("C5").Select: Say limit & " Select locked", Caught() & " " & ActiveCell.Address(0, 0)
  Err.Clear: other.Range("A2").Select: Say limit & " Select unlocked", Caught() & " " & ActiveCell.Address(0, 0)
  Err.Clear: other.Range("C6").Activate: Say limit & " Activate locked", Caught() & " " & ActiveCell.Address(0, 0)
  Err.Clear: Application.Goto other.Range("C7"): Say limit & " Goto locked", Caught() & " " & ActiveCell.Address(0, 0)
  Err.Clear: other.Range("A2:C2").Select: Say limit & " Select both", Caught() & " " & Selection.Address(0, 0)
  Err.Clear: other.Cells.Select: Say limit & " Select all", Caught() & " " & Selection.Address(0, 0)
  other.Unprotect
 Next limit
 Say "end", "done"
 Close #8
End Sub
