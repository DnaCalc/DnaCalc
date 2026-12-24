' A loan in a workbook, from a script. Register the library once for yourself: regsvr32 dnacalc.dll
' Then: cscript //nologo loan.vbs
Option Explicit
Dim app, book, sheet, months, path
Set app = CreateObject("DnaCalc.Application")
Set book = app.Workbooks.Add
Set sheet = book.ActiveSheet

sheet.Range("A1:A4").Value = app.WorksheetFunction.Transpose(Array("Amount", "Rate", "Months", "Payment"))
sheet.Range("B1").Value = 250000
sheet.Range("B2").Value = 0.095
sheet.Range("B2").NumberFormat = "0.00%"
sheet.Range("B3").Value = 240
sheet.Range("B4").Formula = "=-PMT(B2/12,B3,B1)"
sheet.Range("B4").NumberFormat = "#,##0.00"

For Each months In Array(120, 180, 240)
    sheet.Range("B3").Value = months
    WScript.Echo sheet.Range("A4").Value & " over " & months & " months: " & sheet.Range("B4").Text
Next

path = CreateObject("Scripting.FileSystemObject").GetAbsolutePathName("loan.xlsx")
app.DisplayAlerts = False   ' replace the file of an earlier run
book.SaveAs path
WScript.Echo "Saved " & book.Name
book.Close False
app.Quit
