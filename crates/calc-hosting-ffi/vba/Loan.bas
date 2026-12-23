Attribute VB_Name = "Loan"
' A loan in a workbook, from VBA without Excel. The same as loan.c, loan.py and the C# example, and it compiles to a program:
'   calcvba build Loan.basproj --target Exe --out-dir out
Option Explicit

Sub Main()
    Dim book As LongPtr, rates As Variant, i As Long
    Debug.Print "payment by a function: " & Format$(DnaCall("PMT", 0.0925 / 12, 240, -250000), "0.00")
    rates = DnaCall("PMT", Array(0.09 / 12, 0.1 / 12, 0.11 / 12), 240, -250000)
    For i = 1 To 3
        Debug.Print "  at " & (8 + i) & "%: " & Format$(rates(1, i), "0.00")
    Next

    book = DnaWorkbookNew()
    DnaPut book, "A1", "Amount": DnaPut book, "B1", 250000
    DnaPut book, "A2", "Months": DnaPut book, "B2", 240
    DnaPut book, "A3", "Rate": DnaPut book, "B3", 0.0925
    DnaPut book, "A4", "Payment": DnaPut book, "B4", "=PMT(B3/12,B2,-B1)"
    DnaPut book, "A5", "Gr" & ChrW(246) & ChrW(223) & "e " & ChrW(8364): DnaPut book, "B5", "=LEN(A5)&A4"
    Debug.Print "in a workbook: " & Format$(DnaGet(book, "B4"), "0.00") & ", " & DnaGet(book, "B5")
    DnaPut book, "B3", 0.1
    Debug.Print "at 10%: " & Format$(DnaGet(book, "B4"), "0.00")
    DnaPut book, "B2", 0
    Debug.Print "over no months: " & IsError(DnaGet(book, "B4")) & " " & CStr(DnaGet(book, "B4"))

    On Error Resume Next
    DnaPut book, "B6", "=1+"
    Debug.Print "refused: " & Err.Description
    DnaWorkbookClose book
End Sub
