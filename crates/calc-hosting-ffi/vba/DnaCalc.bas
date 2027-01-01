Attribute VB_Name = "DnaCalc"
' DNA Calc in VBA, through Declare on the C library dnacalc: functions, formulas and workbooks, without Excel.
' It is for any VBA: Excel's own, CalcVBA's, and a program that CalcVBA compiles.
'
'   Debug.Print DnaCall("PMT", 0.0925 / 12, 240, -250000)
'   book = DnaWorkbookNew(): DnaPut book, "A1", 5: DnaPut book, "B1", "=A1*2": Debug.Print DnaGet(book, "B1")
'
' A value is a Double, String, Boolean, Empty or an error such as CVErr(2007). More than one is an array from (1, 1).
' Give a Range of Excel as its Value.
Option Explicit

' dna_value. Its last eight bytes are a number, a whole number or an address, by the kind.
Private Type DnaValue
    Kind As Integer
    State As Integer
    Length As Long
    Number As Double
End Type
Private Type DnaWhole
    Kind As Integer
    State As Integer
    Length As Long
    Whole As Long
    High As Long
End Type
Private Type DnaAddress
    Kind As Integer
    State As Integer
    Length As Long
    Address As LongPtr
End Type
Private Type DnaTable
    Rows As Long
    Columns As Long
    Cells As LongPtr
End Type
Private Type DnaSettings
    Size As Long
    Date1904 As Long
    Locale As LongPtr
#If Win32 And Win64 = 0 Then
    Gap As Long
#End If
    Now As Double
    Seed As Double
    Processor As Long
    ExcelVersion As Long
End Type

Private Declare PtrSafe Function dna_processor_of Lib "dnacalc" Alias "dna_processor" (ByVal engine As LongPtr) As Long
Private Declare PtrSafe Function dna_excel_version_of Lib "dnacalc" Alias "dna_excel_version" (ByVal engine As LongPtr) As Long
Private Declare PtrSafe Function dna_engine_new Lib "dnacalc" (ByVal settings As LongPtr, ByRef engine As LongPtr) As Long
Private Declare PtrSafe Function dna_last_error Lib "dnacalc" (ByVal engine As LongPtr) As LongPtr
Private Declare PtrSafe Function dna_length Lib "dnacalc" (ByVal text As LongPtr) As LongPtr
Private Declare PtrSafe Sub dna_copy Lib "dnacalc" (ByVal target As LongPtr, ByVal source As LongPtr, ByVal size As LongPtr)
Private Declare PtrSafe Sub dna_free Lib "dnacalc" (ByVal answer As LongPtr)
Private Declare PtrSafe Function dna_call Lib "dnacalc" (ByVal engine As LongPtr, ByVal name As LongPtr, ByVal arguments As LongPtr, ByVal count As Long, ByRef answer As LongPtr) As Long
Private Declare PtrSafe Function dna_workbook_new Lib "dnacalc" (ByVal engine As LongPtr, ByRef book As LongPtr) As Long
Private Declare PtrSafe Function dna_workbook_open Lib "dnacalc" (ByVal engine As LongPtr, ByVal path As LongPtr, ByRef book As LongPtr) As Long
Private Declare PtrSafe Function dna_workbook_save Lib "dnacalc" (ByVal book As LongPtr, ByVal path As LongPtr) As Long
Private Declare PtrSafe Function dna_workbook_close Lib "dnacalc" (ByVal book As LongPtr) As Long
Private Declare PtrSafe Function dna_enter Lib "dnacalc" (ByVal book As LongPtr, ByVal address As LongPtr, ByVal text As LongPtr) As Long
Private Declare PtrSafe Function dna_set Lib "dnacalc" (ByVal book As LongPtr, ByVal address As LongPtr, ByVal cells As LongPtr, ByVal count As Long) As Long
Private Declare PtrSafe Function dna_get Lib "dnacalc" (ByVal book As LongPtr, ByVal address As LongPtr, ByRef answer As LongPtr) As Long

Private m_engine As LongPtr
Private m_processor As Long
Private m_excel_version As Long

' One worksheet function. An argument can be a value or an array; leave one out as in DnaCall("PMT", r, n, pv, , 1).
Public Function DnaCall(ByVal name As String, ParamArray arguments() As Variant) As Variant
    Dim count As Long, i As Long, size As Long, at As Long, rows As Long, columns As Long, used As Long
    Dim given() As DnaValue, tables() As DnaTable, table As DnaTable, cells() As DnaValue
    Dim text As String, answer As LongPtr
    count = UBound(arguments) + 1
    For i = 0 To count - 1
        size = size + Cells_In(arguments(i))
    Next
    ReDim given(0 To count), tables(0 To count), cells(0 To size)
    For i = 0 To count - 1
        If IsArray(arguments(i)) Then
            table.Cells = VarPtr(cells(at))
            Fill arguments(i), cells, at, rows, columns, text, used
            table.Rows = rows
            table.Columns = columns
            tables(i) = table
            given(i) = Pointed(5, 0, VarPtr(tables(i)))
        Else
            given(i) = Packed(arguments(i), text, used)
        End If
    Next
    Settle given, count, text
    Settle cells, size, text
    Check dna_call(Engine(), StrPtr(name), VarPtr(given(0)), count, answer)
    DnaCall = Taken(answer)
End Function

' Whose processor's last bits the answers have, for Intel's and AMD's differ there: 0 the default, 1 this machine's own,
' 2 a model of Intel's, 3 a model of AMD's. Choose before anything else is called; it then stays.
Public Sub DnaUseProcessor(ByVal processor As Long)
    If m_engine <> 0 Then Err.Raise 5, "DnaCalc", "Choose the processor before anything else is called."
    If processor < 0 Or processor > 3 Then Err.Raise 5, "DnaCalc", "There is no such processor."
    m_processor = processor
End Sub

' Which one is in use: 1, 2 or 3.
Public Function DnaProcessor() As Long
    DnaProcessor = dna_processor_of(Engine())
End Function

' The version of Excel whose answers it gives, by Microsoft's name for it, 2611 for one; 0 is the newest that DNA Calc
' knows. Choose before anything else is called; it then stays.
Public Sub DnaUseExcelVersion(ByVal version As Long)
    If m_engine <> 0 Then Err.Raise 5, "DnaCalc", "Choose the Excel version before anything else is called."
    m_excel_version = version
End Sub

' Which one is in use, 2611 for one.
Public Function DnaExcelVersion() As Long
    DnaExcelVersion = dna_excel_version_of(Engine())
End Function

Public Function DnaWorkbookNew() As LongPtr
    Check dna_workbook_new(Engine(), DnaWorkbookNew)
End Function

Public Function DnaWorkbookOpen(ByVal path As String) As LongPtr
    Check dna_workbook_open(Engine(), StrPtr(path), DnaWorkbookOpen)
End Function

Public Sub DnaWorkbookSave(ByVal book As LongPtr, ByVal path As String)
    Check dna_workbook_save(book, StrPtr(path))
End Sub

' Without saving. Do not use the number of the workbook again.
Public Sub DnaWorkbookClose(ByVal book As LongPtr)
    Check dna_workbook_close(book)
End Sub

' The value of cells, calculated.
Public Function DnaGet(ByVal book As LongPtr, ByVal address As String) As Variant
    Dim answer As LongPtr
    Check dna_get(book, StrPtr(address), answer)
    DnaGet = Taken(answer)
End Function

' Puts a value, an array of them or a formula in cells. An array with two dimensions must have the rows and columns of the cells; a
' flat one fills a row or a column. A formula goes in each cell, and its relative references go along.
Public Sub DnaPut(ByVal book As LongPtr, ByVal address As String, ByVal value As Variant)
    Dim cells() As DnaValue, table As DnaTable, whole As DnaValue, text As String, formula As String
    Dim size As Long, at As Long, rows As Long, columns As Long, used As Long
    If VarType(value) = vbString Then
        If Left$(value, 1) = "=" Then
            formula = value
            Check dna_enter(book, StrPtr(address), StrPtr(formula))
            Exit Sub
        End If
    End If
    size = 1
    If IsArray(value) Then size = Cells_In(value)
    ReDim cells(0 To size)
    If IsArray(value) Then
        Fill value, cells, at, rows, columns, text, used
    Else
        cells(0) = Packed(value, text, used)
    End If
    Settle cells, size, text
    If Second_Size(value) > 0 Then
        table.Rows = rows
        table.Columns = columns
        table.Cells = VarPtr(cells(0))
        whole = Pointed(5, 0, VarPtr(table))
        Check dna_set(book, StrPtr(address), VarPtr(whole), 1)
    Else
        Check dna_set(book, StrPtr(address), VarPtr(cells(0)), size)
    End If
End Sub

Private Function Engine() As LongPtr
    Dim settings As DnaSettings
    If m_engine = 0 Then
        settings.Size = LenB(settings)
        settings.Processor = m_processor
        settings.ExcelVersion = m_excel_version
        If dna_engine_new(VarPtr(settings), m_engine) <> 0 Then Err.Raise 5, "DnaCalc", "DNA Calc did not start: it may not have the chosen processor or know the Excel version."
    End If
    Engine = m_engine
End Function

Private Sub Check(ByVal status As Long)
    Dim words As LongPtr
    If status = 0 Then Exit Sub
    words = dna_last_error(m_engine)
    Err.Raise vbObjectError + 512 + status, "DnaCalc", Characters(words, CLng(dna_length(words)))
End Sub

' How many cells an array has; 0 for one value.
Private Function Cells_In(ByVal value As Variant) As Long
    Dim columns As Long
    If Not IsArray(value) Then Exit Function
    columns = Second_Size(value)
    Cells_In = UBound(value, 1) - LBound(value, 1) + 1
    If columns > 0 Then Cells_In = Cells_In * columns
End Function

' The size of the second dimension; 0 when there is none.
Private Function Second_Size(ByVal value As Variant) As Long
    On Error Resume Next
    Second_Size = UBound(value, 2) - LBound(value, 2) + 1
End Function

' The values of an array, row by row. A flat array is a row, as in Excel.
Private Sub Fill(ByVal value As Variant, cells() As DnaValue, at As Long, rows As Long, columns As Long, text As String, used As Long)
    Dim r As Long, c As Long
    columns = Second_Size(value)
    If columns = 0 Then
        rows = 1
        columns = UBound(value) - LBound(value) + 1
        For c = LBound(value) To UBound(value)
            cells(at) = Packed(value(c), text, used)
            at = at + 1
        Next
        Exit Sub
    End If
    rows = UBound(value, 1) - LBound(value, 1) + 1
    For r = LBound(value, 1) To UBound(value, 1)
        For c = LBound(value, 2) To UBound(value, 2)
            cells(at) = Packed(value(r, c), text, used)
            at = at + 1
        Next
    Next
End Sub

' A value for the library. The characters of all the values stand in one string, `text`, of which `used` are taken, and a text's
' address is its place there until Settle.
Private Function Packed(ByVal value As Variant, text As String, used As Long) As DnaValue
    Dim length As Long
    Select Case VarType(value)
        Case vbEmpty, vbNull
        Case vbString
            length = Len(value)
            If used + length > Len(text) Then text = text & String$(used + length + 64, " ")
            If length > 0 Then Mid$(text, used + 1, length) = value
            Packed = Pointed(2, length, used)
            used = used + length
        Case vbBoolean
            If value Then Packed = Whole(3, 1) Else Packed = Whole(3, 0)
        Case vbError
            If IsMissing(value) Then
                Packed.Kind = 6
            Else
                Packed = Whole(4, CLng(value))
            End If
        Case Else
            Packed.Kind = 1
            Packed.Number = CDbl(value)
    End Select
End Function

Private Function Whole(ByVal kind As Integer, ByVal number As Long) As DnaValue
    Dim made As DnaWhole, value As DnaValue
    made.Kind = kind
    made.Whole = number
    dna_copy VarPtr(value), VarPtr(made), 16
    Whole = value
End Function

Private Function Pointed(ByVal kind As Integer, ByVal length As Long, ByVal address As LongPtr) As DnaValue
    Dim made As DnaAddress, value As DnaValue
    made.Kind = kind
    made.Length = length
    made.Address = address
    dna_copy VarPtr(value), VarPtr(made), LenB(made)
    Pointed = value
End Function

Private Sub Settle(cells() As DnaValue, ByVal count As Long, text As String)
    Dim i As Long, cell As DnaValue, made As DnaAddress
    For i = 0 To count - 1
        cell = cells(i)
        If cell.Kind = 2 Then
            dna_copy VarPtr(made), VarPtr(cell), LenB(made)
            cells(i) = Pointed(2, made.Length, StrPtr(text) + 2 * made.Address)
        End If
    Next
End Sub

' An answer as VBA's own values.
Private Function Taken(ByVal answer As LongPtr) As Variant
    Dim table As DnaTable, cells() As DnaValue, cell As DnaValue, made() As Variant, r As Long, c As Long
    dna_copy VarPtr(table), answer, LenB(table)
    ReDim cells(0 To table.Rows * table.Columns - 1)
    dna_copy VarPtr(cells(0)), table.Cells, 16 * table.Rows * table.Columns
    If table.Rows * table.Columns = 1 Then
        cell = cells(0)
        Taken = One(cell)
    Else
        ReDim made(1 To table.Rows, 1 To table.Columns)
        For r = 1 To table.Rows
            For c = 1 To table.Columns
                cell = cells((r - 1) * table.Columns + c - 1)
                made(r, c) = One(cell)
            Next
        Next
        Taken = made
    End If
    dna_free answer
End Function

Private Function One(value As DnaValue) As Variant
    Dim made As DnaWhole, place As DnaAddress
    If value.Kind = 0 And value.State = 4 Then Err.Raise 5, "DnaCalc", "The cell's formula uses something DNA Calc cannot do yet."
    Select Case value.Kind
        Case 1
            One = value.Number
        Case 2
            dna_copy VarPtr(place), VarPtr(value), LenB(place)
            One = Characters(place.Address, value.Length)
        Case 3, 4
            dna_copy VarPtr(made), VarPtr(value), 16
            If value.Kind = 3 Then One = (made.Whole <> 0) Else One = CVErr(made.Whole)
        Case 8
            One = CDate(value.Number)
    End Select
End Function

Private Function Characters(ByVal address As LongPtr, ByVal length As Long) As String
    Dim text As String
    text = String$(length, " ")
    If length > 0 Then dna_copy StrPtr(text), address, 2 * length
    Characters = text
End Function
