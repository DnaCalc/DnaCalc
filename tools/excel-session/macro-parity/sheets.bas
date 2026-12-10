Option Explicit

Public Sub AddAndNameSheet()
    Dim tab As Worksheet
    Set tab = ThisWorkbook.Worksheets.Add(After:=Worksheets("Spare"))
    tab.Name = "Summary"
    tab.Range("A1").Formula = "=SUM(Data!B2:B6)"
    Observe 2, 1, tab.Index
    Observe 2, 2, tab.Range("A1").Value2
End Sub

Public Sub CopySheetInBook()
    Worksheets("Data").Copy After:=Worksheets("Spare")
    ActiveSheet.Name = "Working Copy"
    Observe 3, 1, ActiveSheet.Range("A2").Value2
    Observe 3, 2, ThisWorkbook.Worksheets.Count
End Sub

Public Sub MoveAndHideSheet()
    Worksheets("Spare").Move Before:=Worksheets("Data")
    Worksheets("Spare").Visible = xlSheetVeryHidden
    Observe 4, 1, Worksheets("Spare").Index
    Observe 4, 2, Worksheets("Spare").Visible
End Sub

Public Sub DeleteSheet()
    Application.DisplayAlerts = False
    Worksheets("Spare").Delete
    Application.DisplayAlerts = True
    Observe 5, 1, ThisWorkbook.Worksheets.Count
End Sub

Public Sub ProtectOpenInput()
    Range("G2").Locked = False
    ActiveSheet.Protect Contents:=True, AllowFiltering:=True
    Range("G2").Value2 = "Editable"
    Observe 6, 1, ActiveSheet.ProtectContents
    Observe 6, 2, Range("G2").Locked
    Observe 6, 3, Range("G2").Value2
End Sub

Public Sub ProtectWithPassword()
    ActiveSheet.Protect Password:="fixture", Contents:=True, DrawingObjects:=True, Scenarios:=False
    Observe 7, 1, ActiveSheet.ProtectContents
    Observe 7, 2, ActiveSheet.ProtectDrawingObjects
    Observe 7, 3, ActiveSheet.ProtectScenarios
End Sub

Public Sub UnprotectAndWrite()
    ActiveSheet.Protect Password:="fixture"
    ActiveSheet.Unprotect Password:="fixture"
    Range("B2").Value2 = 9
    Observe 8, 1, ActiveSheet.ProtectContents
    Observe 8, 2, Range("D2").Value2
End Sub

Public Sub SelectionAndWindow()
    ActiveWindow.Zoom = 125
    Range("C4").Select
    Observe 9, 1, ActiveWindow.Zoom
    Observe 9, 2, Selection.Address
    Observe 9, 3, ActiveCell.Value2
End Sub
