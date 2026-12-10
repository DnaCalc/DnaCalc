Option Explicit

Public Sub DefineWorkbookName()
    ThisWorkbook.Names.Add Name:="OrderQuantities", RefersTo:="=Data!$B$2:$B$6"
    Range("G2").Formula = "=SUM(OrderQuantities)"
    Observe 2, 1, Range("G2").Value2
    Observe 2, 2, ThisWorkbook.Names("OrderQuantities").RefersToRange.Address
End Sub

Public Sub DefineSheetName()
    ActiveSheet.Names.Add Name:="LocalRate", RefersTo:="=Data!$C$2"
    Range("G2").Formula = "=LocalRate"
    Observe 3, 1, Range("G2").Value2
End Sub

Public Sub RetargetName()
    Dim item As Name
    Set item = ThisWorkbook.Names.Add(Name:="UnitRate", RefersTo:="=Data!$C$2")
    Range("G2").Formula = "=UnitRate"
    item.RefersTo = "=Data!$C$3"
    Observe 4, 1, Range("G2").Value2
End Sub

Public Sub ListValidation()
    With Range("G2:G6").Validation
        .Add Type:=xlValidateList, AlertStyle:=xlValidAlertStop, Formula1:="North,West"
        .IgnoreBlank = True
        .InCellDropdown = True
        .InputTitle = "Region"
        .ShowInput = True
        Observe 5, 1, .Type
        Observe 5, 2, "list " & .Formula1
    End With
    Range("G2").Value2 = "West"
End Sub

Public Sub WholeNumberValidation()
    With Range("B2:B6").Validation
        .Add Type:=xlValidateWholeNumber, AlertStyle:=xlValidAlertStop, _
            Operator:=xlBetween, Formula1:="1", Formula2:="20"
        .ErrorTitle = "Quantity"
        .ErrorMessage = "Enter 1 to 20"
        .ShowError = True
        Observe 6, 1, .ShowError
        Observe 6, 2, .Operator
    End With
    Range("B2").Value2 = 30
    Observe 6, 3, Range("B2").Value2
End Sub

Public Sub ClearValidation()
    With Range("G2").Validation
        .Add Type:=xlValidateList, Formula1:="Open,Closed"
        Observe 7, 1, .Type
        .Delete
    End With
End Sub

Public Sub HighlightThreshold()
    Dim rule As FormatCondition
    Set rule = Range("B2:B6").FormatConditions.Add(Type:=xlCellValue, _
        Operator:=xlGreater, Formula1:="5")
    rule.Interior.Color = RGB(220, 240, 200)
    Observe 8, 1, Range("B2:B6").FormatConditions.Count
    Observe 8, 2, rule.Interior.Color
    Observe 8, 3, Range("B4").DisplayFormat.Interior.Color
End Sub

Public Sub ExpressionFormat()
    Dim rule As FormatCondition
    Set rule = Range("A2:E6").FormatConditions.Add(Type:=xlExpression, Formula1:="=$E2=""West""")
    rule.Font.Bold = True
    rule.Font.Color = RGB(42, 63, 144)
    rule.StopIfTrue = False
    Observe 9, 1, rule.StopIfTrue
    Observe 9, 2, Range("A2").DisplayFormat.Font.Bold
End Sub
