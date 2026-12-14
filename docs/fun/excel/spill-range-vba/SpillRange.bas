Option Explicit

' Spill Range for Excel: the dnacalc.com game, running in a real worksheet.
' Each falling piece is a dynamic-array formula that Excel spills into the well (A1:J20).
' Landing turns the spill into values; a full row is summed by Excel and its cells are deleted
' and shifted down. A piece with nowhere to go gets Excel's own #SPILL!.
' Our own code (DNA Calc). Keys: Left/Right move, Up or X rotate, Down soft drop,
' Space hard drop, P pause (manual calculation), O outlines, F9 new sheet.

#If VBA7 Then
Private Declare PtrSafe Function GetAsyncKeyState Lib "user32" (ByVal vKey As Long) As Integer
Private Declare PtrSafe Function GetForegroundWindow Lib "user32" () As LongPtr
Private Declare PtrSafe Function QueryPerformanceCounter Lib "kernel32" (lpCount As Currency) As Long
Private Declare PtrSafe Function QueryPerformanceFrequency Lib "kernel32" (lpFrequency As Currency) As Long
Private Declare PtrSafe Sub Sleep Lib "kernel32" (ByVal ms As Long)
#Else
Private Declare Function GetAsyncKeyState Lib "user32" (ByVal vKey As Long) As Integer
Private Declare Function GetForegroundWindow Lib "user32" () As Long
Private Declare Function QueryPerformanceCounter Lib "kernel32" (lpCount As Currency) As Long
Private Declare Function QueryPerformanceFrequency Lib "kernel32" (lpFrequency As Currency) As Long
Private Declare Sub Sleep Lib "kernel32" (ByVal ms As Long)
#End If

Private Const SHEET_NAME As String = "Spill Range"
Private Const W As Long = 10
Private Const H As Long = 20

' Panel cells (columns L:Q)
Private Const CELL_NEXTF As String = "L4"
Private Const CELL_SCORE As String = "L10"
Private Const CELL_BITS As String = "L11"
Private Const CELL_ROWSLEVEL As String = "L14"
Private Const CELL_LAST As String = "L15"
Private Const CELL_OUTLINES As String = "L17"

Private Type Piece
    k As Long
    h As Long
    w As Long
    m(0 To 3, 0 To 3) As Long
    v(0 To 3, 0 To 3) As Long
    x As Long
    y As Long
    t As Boolean
    f As String
    col As Long
    oh As Long
    ow As Long
    om(0 To 3, 0 To 3) As Long
    ov(0 To 3, 0 To 3) As Long
End Type

Private Type TDouble
    d As Double
End Type

Private Type TBytes
    b(0 To 7) As Byte
End Type

Private board(0 To 19, 0 To 9) As Long
Private boardC(0 To 19, 0 To 9) As Long
Private bag(0 To 6) As Long
Private bagN As Long
Private seqN As Long
Private score As Double
Private rowsN As Long
Private levelN As Long
Private running As Boolean
Private over As Boolean
Private loopActive As Boolean
Private cur As Piece
Private nxt As Piece
Private hasCur As Boolean
Private hasNxt As Boolean

' What is drawn on the sheet for the current piece
Private drawn As Boolean
Private dP As Piece
Private dFormula As Boolean
Private ghostN As Long
Private ghostR(0 To 3) As Long
Private ghostC(0 To 3) As Long

Private keyDown(0 To 255) As Boolean
Private keyRepeat(0 To 255) As Double
Private gWhere As String
Private gWs As Worksheet
Private paintDepth As Long
Private gOutlines As Long ' 0 unknown, 1 on, 2 off
Private savedCalc As Long
Private calcSaved As Boolean

' ---------- colours ----------

Private Function Colour(ByVal name As String) As Long
    Select Case name
        Case "paper": Colour = RGB(&HFB, &HFC, &HFD)
        Case "ink": Colour = RGB(&H1D, &H27, &H33)
        Case "muted": Colour = RGB(&H66, &H72, &H7F)
        Case "grid": Colour = RGB(&HE2, &HE6, &HEB)
        Case "head": Colour = RGB(&HF2, &HF4, &HF7)
        Case "cell": Colour = RGB(&HFF, &HFF, &HFF)
        Case "select": Colour = RGB(&H1E, &H7B, &H4B)
        Case "spill": Colour = RGB(&H1F, &H6F, &HD1)
        Case "err": Colour = RGB(&HB4, &H23, &H2A)
        Case "p0": Colour = RGB(&H8F, &HD3, &HA8)
        Case "p1": Colour = RGB(&HFF, &HE5, &H8A)
        Case "p2": Colour = RGB(&HF7, &HA7, &HA8)
        Case "p3": Colour = RGB(&H9C, &HC3, &HEC)
        Case "p4": Colour = RGB(&HC9, &HB2, &HEC)
        Case "p5": Colour = RGB(&HFF, &HC9, &H8A)
        Case Else: Colour = RGB(&HA8, &HE0, &HE0)
    End Select
End Function

Private Function PieceColour(ByVal k As Long) As Long
    Select Case k
        Case 0: PieceColour = Colour("p3")
        Case 1: PieceColour = Colour("p1")
        Case 2: PieceColour = Colour("p4")
        Case 3: PieceColour = Colour("p5")
        Case 4: PieceColour = Colour("p3")
        Case 5: PieceColour = Colour("p0")
        Case Else: PieceColour = Colour("p2")
    End Select
End Function


Private Function Ws() As Worksheet
    If gWs Is Nothing Then Set gWs = ThisWorkbook.Worksheets(SHEET_NAME)
    Set Ws = gWs
End Function

' Screen updates are switched off once for a whole move, however deep the calls go.
Private Sub BeginPaint()
    If paintDepth = 0 Then Application.ScreenUpdating = False
    paintDepth = paintDepth + 1
End Sub

Private Sub EndPaint()
    paintDepth = paintDepth - 1
    If paintDepth <= 0 Then paintDepth = 0: Application.ScreenUpdating = True
End Sub

Private Function AddTo(ByVal acc As Range, ByVal r As Range) As Range
    If acc Is Nothing Then Set AddTo = r Else Set AddTo = Application.Union(acc, r)
End Function

Private Function Q(ByVal s As String) As String
    Q = Chr(34) & s & Chr(34)
End Function

' ---------- time ----------

Private Function NowMs() As Double
    Dim c As Currency, f As Currency
    QueryPerformanceCounter c
    QueryPerformanceFrequency f
    NowMs = CDbl(c) / CDbl(f) * 1000#
End Function

Private Function IntervalMs() As Double
    Dim ms As Double
    ms = 700 - (levelN - 1) * 60
    If ms < 90 Then ms = 90
    IntervalMs = ms
End Function

' ---------- pieces ----------

Private Sub SetRow(p As Piece, ByVal r As Long, ByVal bits As String)
    Dim i As Long
    For i = 1 To Len(bits)
        p.m(r, i - 1) = CLng(Mid$(bits, i, 1))
    Next i
End Sub

Private Function Solid(p As Piece) As Boolean
    Dim y As Long, x As Long
    Solid = True
    For y = 0 To p.h - 1
        For x = 0 To p.w - 1
            If p.m(y, x) = 0 Then Solid = False
        Next x
    Next y
End Function

Private Function LiteralFormula(p As Piece) As String
    Dim y As Long, x As Long, s As String, rowS As String
    s = "=VSTACK("
    For y = 0 To p.h - 1
        rowS = "{"
        For x = 0 To p.w - 1
            If x > 0 Then rowS = rowS & ","
            If p.m(y, x) <> 0 Then rowS = rowS & CStr(p.v(y, x)) Else rowS = rowS & Q("")
        Next x
        If y > 0 Then s = s & ","
        s = s & rowS & "}"
    Next y
    LiteralFormula = s & ")"
End Function

Private Function MakePiece(ByVal k As Long) As Piece
    Dim p As Piece, y As Long, x As Long
    p.k = k
    Select Case k
        Case 0: p.h = 1: p.w = 4: SetRow p, 0, "1111"
        Case 1: p.h = 2: p.w = 2: SetRow p, 0, "11": SetRow p, 1, "11"
        Case 2: p.h = 2: p.w = 3: SetRow p, 0, "111": SetRow p, 1, "010"
        Case 3: p.h = 3: p.w = 2: SetRow p, 0, "10": SetRow p, 1, "10": SetRow p, 2, "11"
        Case 4: p.h = 3: p.w = 2: SetRow p, 0, "01": SetRow p, 1, "01": SetRow p, 2, "11"
        Case 5: p.h = 2: p.w = 3: SetRow p, 0, "011": SetRow p, 1, "110"
        Case Else: p.h = 2: p.w = 3: SetRow p, 0, "110": SetRow p, 1, "011"
    End Select
    For y = 0 To p.h - 1
        For x = 0 To p.w - 1
            If p.m(y, x) <> 0 Then seqN = seqN + 1: p.v(y, x) = seqN
        Next x
    Next y
    ' The formula names the numbers its cells really hold: SEQUENCE's third argument is the start.
    If Solid(p) Then
        p.f = "=SEQUENCE(" & p.h & "," & p.w & "," & p.v(0, 0) & ")"
    Else
        p.f = LiteralFormula(p)
    End If
    p.col = PieceColour(k)
    p.x = (W - p.w) \ 2
    p.y = 0
    p.t = False
    p.oh = p.h: p.ow = p.w
    For y = 0 To 3
        For x = 0 To 3
            p.om(y, x) = p.m(y, x): p.ov(y, x) = p.v(y, x)
        Next x
    Next y
    MakePiece = p
End Function

Private Function Rotated(p As Piece) As Piece
    ' Clockwise, as the web game: new(r, c) = old(oldH - 1 - c, r).
    Dim r As Piece, y As Long, x As Long
    r = p
    r.h = p.w: r.w = p.h
    For y = 0 To 3
        For x = 0 To 3
            r.m(y, x) = 0: r.v(y, x) = 0
        Next x
    Next y
    For y = 0 To r.h - 1
        For x = 0 To r.w - 1
            r.m(y, x) = p.m(p.h - 1 - x, y)
            r.v(y, x) = p.v(p.h - 1 - x, y)
        Next x
    Next y
    r.t = Not p.t
    Rotated = r
End Function

Private Function SameAsOriginal(p As Piece) As Boolean
    Dim y As Long, x As Long
    SameAsOriginal = False
    If p.h <> p.oh Or p.w <> p.ow Then Exit Function
    For y = 0 To p.h - 1
        For x = 0 To p.w - 1
            If p.m(y, x) <> p.om(y, x) Or p.v(y, x) <> p.ov(y, x) Then Exit Function
        Next x
    Next y
    SameAsOriginal = True
End Function

Private Function TransposeOfOriginal(p As Piece) As Boolean
    Dim y As Long, x As Long
    TransposeOfOriginal = False
    If p.h <> p.ow Or p.w <> p.oh Then Exit Function
    For y = 0 To p.h - 1
        For x = 0 To p.w - 1
            If p.m(y, x) <> p.om(x, y) Or p.v(y, x) <> p.ov(x, y) Then Exit Function
        Next x
    Next y
    TransposeOfOriginal = True
End Function

Private Function Sequential(p As Piece, ByVal byColumns As Boolean, ByVal stepV As Long) As Boolean
    Dim i As Long, n As Long, y As Long, x As Long, expect As Long
    n = p.h * p.w
    expect = IIf(byColumns, p.v(0, 0), p.v(0, 0))
    For i = 0 To n - 1
        If byColumns Then
            x = i \ p.h: y = i Mod p.h
        Else
            y = i \ p.w: x = i Mod p.w
        End If
        If p.v(y, x) <> p.v(0, 0) + i * stepV Then Sequential = False: Exit Function
    Next i
    Sequential = True
End Function

' The formula that really produces the piece's current cells.
Private Function CurFormula(p As Piece) As String
    If SameAsOriginal(p) Then CurFormula = p.f: Exit Function
    If TransposeOfOriginal(p) Then CurFormula = "=TRANSPOSE(" & Mid$(p.f, 2) & ")": Exit Function
    If Solid(p) Then
        If Sequential(p, False, 1) Then CurFormula = "=SEQUENCE(" & p.h & "," & p.w & "," & p.v(0, 0) & ")": Exit Function
        If Sequential(p, True, 1) Then CurFormula = "=TRANSPOSE(SEQUENCE(" & p.w & "," & p.h & "," & p.v(0, 0) & "))": Exit Function
        If Sequential(p, False, -1) Then CurFormula = "=SEQUENCE(" & p.h & "," & p.w & "," & p.v(0, 0) & ",-1)": Exit Function
        If Sequential(p, True, -1) Then CurFormula = "=TRANSPOSE(SEQUENCE(" & p.w & "," & p.h & "," & p.v(0, 0) & ",-1))": Exit Function
    End If
    CurFormula = LiteralFormula(p)
End Function

Private Function Fits(p As Piece, ByVal dx As Long, ByVal dy As Long) As Boolean
    Dim y As Long, x As Long, bx As Long, by As Long
    Fits = False
    For y = 0 To p.h - 1
        For x = 0 To p.w - 1
            If p.m(y, x) <> 0 Then
                bx = p.x + x + dx: by = p.y + y + dy
                If bx < 0 Or bx >= W Or by >= H Then Exit Function
                If by >= 0 Then
                    If board(by, bx) <> 0 Then Exit Function
                End If
            End If
        Next x
    Next y
    Fits = True
End Function

Private Function Draw7() As Long
    Dim i As Long, j As Long, t As Long
    If bagN = 0 Then
        For i = 0 To 6: bag(i) = i: Next i
        For i = 6 To 1 Step -1
            j = Int(Rnd() * (i + 1))
            t = bag(i): bag(i) = bag(j): bag(j) = t
        Next i
        bagN = 7
    End If
    bagN = bagN - 1
    Draw7 = bag(bagN)
End Function

' ---------- drawing ----------

Private Function WellCell(ByVal r As Long, ByVal c As Long) As Range
    Set WellCell = Ws.Cells(r + 1, c + 1)
End Function

Private Sub EraseDrawn()
    gWhere = "EraseDrawn"
    Dim y As Long, x As Long, i As Long, u As Range
    If drawn Then
        If dFormula Then WellCell(dP.y, dP.x).ClearContents
        For y = 0 To dP.h - 1
            For x = 0 To dP.w - 1
                If dP.m(y, x) <> 0 Then Set u = AddTo(u, WellCell(dP.y + y, dP.x + x))
            Next x
        Next y
        If Not u Is Nothing Then
            If Not dFormula Then u.ClearContents
            u.Interior.ColorIndex = xlColorIndexNone
            u.Font.Bold = False
        End If
        drawn = False
    End If
    Set u = Nothing
    For i = 0 To ghostN - 1
        Set u = AddTo(u, WellCell(ghostR(i), ghostC(i)))
    Next i
    If Not u Is Nothing Then u.Borders.LineStyle = xlLineStyleNone
    ghostN = 0
End Sub

Private Function IsCurSolid(ByVal r As Long, ByVal c As Long) As Boolean
    Dim y As Long, x As Long
    y = r - cur.y: x = c - cur.x
    IsCurSolid = False
    If y < 0 Or x < 0 Or y >= cur.h Or x >= cur.w Then Exit Function
    IsCurSolid = (cur.m(y, x) <> 0)
End Function


Private Function OutlinesOn() As Boolean
    If gOutlines = 0 Then gOutlines = IIf(Left$(CStr(Ws.Range(CELL_OUTLINES).Value), 1) = ChrW(9745), 1, 2)
    OutlinesOn = (gOutlines = 1)
End Function

Private Sub DrawPiece()
    gWhere = "DrawPiece"
    Dim y As Long, x As Long, gy As Long, boxFree As Boolean, e As Long, u As Range, g As Range
    BeginPaint
    EraseDrawn
    If hasCur Then
        If OutlinesOn() Then
            gy = 0
            Do While Fits(cur, 0, gy + 1)
                gy = gy + 1
            Loop
            If gy > 0 Then
                For y = 0 To cur.h - 1
                    For x = 0 To cur.w - 1
                        If cur.m(y, x) <> 0 Then
                            If Not IsCurSolid(cur.y + y + gy, cur.x + x) Then
                                Set g = AddTo(g, WellCell(cur.y + y + gy, cur.x + x))
                                ghostR(ghostN) = cur.y + y + gy: ghostC(ghostN) = cur.x + x: ghostN = ghostN + 1
                            End If
                        End If
                    Next x
                Next y
                If Not g Is Nothing Then
                    For e = xlEdgeLeft To xlEdgeRight
                        With g.Borders(e)
                            .LineStyle = xlDash
                            .Weight = xlThin
                            .Color = Colour("muted")
                        End With
                    Next e
                    If g.Areas.Count > 1 Or g.Cells.Count > 1 Then
                        ' Inside edges of a ghost made of adjoining cells are dashed too, as in the web game.
                        For e = xlInsideVertical To xlInsideHorizontal
                            On Error Resume Next
                            With g.Borders(e)
                                .LineStyle = xlDash
                                .Weight = xlThin
                                .Color = Colour("muted")
                            End With
                            On Error GoTo 0
                        Next e
                    End If
                End If
            End If
        End If
        ' A spill needs its whole rectangle blank: only then is the piece a live formula.
        boxFree = True
        For y = 0 To cur.h - 1
            For x = 0 To cur.w - 1
                If board(cur.y + y, cur.x + x) <> 0 Then boxFree = False
            Next x
        Next y
        If boxFree Then WellCell(cur.y, cur.x).Formula2 = CurFormula(cur)
        For y = 0 To cur.h - 1
            For x = 0 To cur.w - 1
                If cur.m(y, x) <> 0 Then
                    If Not boxFree Then WellCell(cur.y + y, cur.x + x).Value2 = cur.v(y, x)
                    Set u = AddTo(u, WellCell(cur.y + y, cur.x + x))
                End If
            Next x
        Next y
        u.Interior.Color = cur.col
        u.Font.Bold = True
        dP = cur: dFormula = boxFree: drawn = True
        Ws.Range(WellCell(cur.y, cur.x), WellCell(cur.y + cur.h - 1, cur.x + cur.w - 1)).Select
        WellCell(cur.y, cur.x).Activate
    End If
    EndPaint
End Sub

Private Function BitsHex(ByVal d As Double) As String
    Dim a As TDouble, b As TBytes, i As Long, s As String
    a.d = d
    LSet b = a
    For i = 7 To 0 Step -1
        s = s & Right$("0" & Hex$(b.b(i)), 2)
    Next i
    BitsHex = LCase$(s)
End Function

Private Sub Bars()
    gWhere = "Bars"
    With Ws
        If hasNxt Then .Range(CELL_NEXTF).Value = nxt.f Else .Range(CELL_NEXTF).Value = ""
        .Range(CELL_SCORE).Value = score
        .Range(CELL_BITS).Value = "bits " & BitsHex(score)
        .Range(CELL_ROWSLEVEL).Value = rowsN & " " & ChrW(183) & " " & levelN
    End With
End Sub

Private Sub DrawNext()
    gWhere = "DrawNext"
    Dim y As Long, x As Long, r0 As Long, c0 As Long, area As Range
    BeginPaint
    Set area = Ws.Range("M5:P7")
    area.Interior.Color = Colour("cell")
    area.Borders.LineStyle = xlLineStyleNone
    If hasNxt Then
        r0 = 5 + (3 - nxt.h) \ 2
        c0 = 13 + (4 - nxt.w) \ 2
        For y = 0 To nxt.h - 1
            For x = 0 To nxt.w - 1
                With Ws.Cells(r0 + y, c0 + x)
                    .Borders.LineStyle = xlContinuous
                    .Borders.Color = Colour("grid")
                    If nxt.m(y, x) <> 0 Then .Interior.Color = nxt.col
                End With
            Next x
        Next y
    End If
    EndPaint
End Sub

' ---------- game ----------

Private Sub ClearWell()
    With Ws.Range("A1:J20")
        .ClearContents
        .Interior.ColorIndex = xlColorIndexNone
        .Borders.LineStyle = xlLineStyleNone
        .Font.Bold = False
        .Font.Color = Colour("ink")
        .ShrinkToFit = False
    End With
    drawn = False: ghostN = 0
End Sub

Private Sub NewGame()
    Dim y As Long, x As Long
    BeginPaint
    RestoreCalc
    HideDialog
    ShowPause False
    ClearWell
    For y = 0 To H - 1
        For x = 0 To W - 1
            board(y, x) = 0: boardC(y, x) = 0
        Next x
    Next y
    score = 0: rowsN = 0: levelN = 1: seqN = 0: bagN = 0
    hasCur = False: hasNxt = False: over = False
    Ws.Range(CELL_LAST).Value = "last row: none yet"
    running = True
    Spawn
    EndPaint
End Sub

Private Sub Spawn()
    gWhere = "Spawn"
    If hasNxt Then cur = nxt Else cur = MakePiece(Draw7())
    hasCur = True
    nxt = MakePiece(Draw7()): hasNxt = True
    If Not Fits(cur, 0, 0) Then GameOver: Exit Sub
    Bars
    DrawNext
    DrawPiece
End Sub

Private Sub Fall()
    If Not running Or Not hasCur Then Exit Sub
    If Fits(cur, 0, 1) Then
        cur.y = cur.y + 1
        DrawPiece
    Else
        LockPiece
    End If
End Sub

Private Sub HardDrop()
    Dim d As Long
    If Not running Or Not hasCur Then Exit Sub
    Do While Fits(cur, 0, 1)
        cur.y = cur.y + 1: d = d + 1
    Loop
    score = score + d
    LockPiece
    Bars
End Sub

Private Sub RotatePiece()
    gWhere = "RotatePiece"
    Dim r As Piece, kicks As Variant, i As Long
    r = Rotated(cur)
    kicks = Array(0, -1, 1, -2, 2)
    For i = 0 To 4
        If Fits(r, kicks(i), 0) Then
            r.x = r.x + kicks(i)
            cur = r
            Bars
            DrawPiece
            Exit Sub
        End If
    Next i
End Sub

Private Sub LockPiece()
    gWhere = "LockPiece"
    Dim y As Long, x As Long, by As Long, full() As Long, nFull As Long
    Dim total As Double, bonus As Long, refs As String, i As Long, r As Long
    BeginPaint
    EraseDrawn
    For y = 0 To cur.h - 1
        For x = 0 To cur.w - 1
            If cur.m(y, x) <> 0 Then
                by = cur.y + y
                If by < 0 Then GameOver: Exit Sub
                board(by, cur.x + x) = cur.v(y, x)
                boardC(by, cur.x + x) = cur.col
                With WellCell(by, cur.x + x)
                    .Value2 = cur.v(y, x)
                    .Interior.Color = cur.col
                    .Font.Bold = False
                End With
            End If
        Next x
    Next y
    hasCur = False
    ReDim full(0 To H - 1)
    nFull = 0
    For y = 0 To H - 1
        For x = 0 To W - 1
            If board(y, x) = 0 Then Exit For
        Next x
        If x = W Then full(nFull) = y: nFull = nFull + 1
    Next y
    If nFull > 0 Then
        ' Excel sums the rows: contiguous rows as one range, others listed.
        If full(nFull - 1) - full(0) = nFull - 1 Then
            refs = "A" & (full(0) + 1) & ":J" & (full(nFull - 1) + 1)
        Else
            For i = 0 To nFull - 1
                If i > 0 Then refs = refs & ","
                refs = refs & "A" & (full(i) + 1) & ":J" & (full(i) + 1)
            Next i
        End If
        gWhere = "LockPiece SUM(" & refs & ")"
        total = CDbl(Ws.Evaluate("SUM(" & refs & ")"))
        bonus = Choose(nFull, 1, 3, 5, 8)
        score = score + total * levelN * bonus
        rowsN = rowsN + nFull
        Ws.Range(CELL_LAST).Value = "last: =SUM(" & refs & ") = " & total & IIf(nFull > 1, " " & ChrW(215) & bonus, "")
        For i = 0 To nFull - 1
            Ws.Range("A" & (full(i) + 1) & ":J" & (full(i) + 1)).Interior.Color = Colour("select")
        Next i
        Bars
        Application.ScreenUpdating = True
        DoEvents
        Sleep 180
        Application.ScreenUpdating = False
        For i = 0 To nFull - 1
            r = full(i)
            Ws.Range("A" & (r + 1) & ":J" & (r + 1)).Delete Shift:=xlShiftUp
            Ws.Range("A1:J1").Insert Shift:=xlShiftDown
            With Ws.Range("A1:J1")
                .ClearContents
                .Interior.ColorIndex = xlColorIndexNone
                .Borders.LineStyle = xlLineStyleNone
                .Font.Bold = False
                .Font.Name = "Consolas"
                .Font.Size = 10
                .Font.Color = Colour("ink")
                .HorizontalAlignment = xlRight
                .NumberFormat = "General"
            End With
            For y = r To 1 Step -1
                For x = 0 To W - 1
                    board(y, x) = board(y - 1, x): boardC(y, x) = boardC(y - 1, x)
                Next x
            Next y
            For x = 0 To W - 1
                board(0, x) = 0: boardC(0, x) = 0
            Next x
        Next i
        levelN = 1 + rowsN \ 8
    End If
    Spawn
    EndPaint
End Sub

Private Sub GameOver()
    gWhere = "GameOver"
    Dim nameBox As String, f As String
    running = False: over = True
    EraseDrawn
    f = cur.f
    nameBox = Replace(WellCell(cur.y, cur.x).Address, "$", "")
    ' The real thing: Excel cannot spill the new formula and shows #SPILL!.
    WellCell(cur.y, cur.x).Formula2 = CurFormula(cur)
    WellCell(cur.y, cur.x).ShrinkToFit = True
    WellCell(cur.y, cur.x).Select
    hasCur = False
    paintDepth = 0
    Application.ScreenUpdating = True
    ShowDialog "Spill Range", "#SPILL!", True, _
        "Spill range isn't blank. " & f & " at " & nameBox & " wanted cells that were already full.", _
        "Score " & Format$(score, "#,##0") & " (bits " & BitsHex(score) & ") " & ChrW(183) & " " & rowsN & " rows summed " & ChrW(183) & " level " & levelN, _
        "New sheet"
End Sub

Private Sub Act(ByVal a As String)
    If Not running Or Not hasCur Then Exit Sub
    Select Case a
        Case "left"
            If Fits(cur, -1, 0) Then cur.x = cur.x - 1: DrawPiece
        Case "right"
            If Fits(cur, 1, 0) Then cur.x = cur.x + 1: DrawPiece
        Case "soft"
            If Fits(cur, 0, 1) Then
                cur.y = cur.y + 1: score = score + 1: Bars: DrawPiece
            Else
                LockPiece
            End If
        Case "rot"
            RotatePiece
        Case "hard"
            HardDrop
    End Select
End Sub

' ---------- loop and keys ----------

Private Function KeyIsDown(ByVal vk As Long) As Boolean
    KeyIsDown = (GetAsyncKeyState(vk) And &H8000) <> 0
End Function

Private Function Pressed(ByVal vk As Long, ByVal t As Double, ByVal repeats As Boolean, ByVal firstMs As Double, ByVal nextMs As Double) As Boolean
    Dim d As Boolean
    d = KeyIsDown(vk)
    Pressed = False
    If d And Not keyDown(vk) Then
        Pressed = True: keyRepeat(vk) = t + firstMs
    ElseIf d And repeats Then
        If t >= keyRepeat(vk) Then Pressed = True: keyRepeat(vk) = t + nextMs
    End If
    keyDown(vk) = d
End Function

Private Sub PollKeys(ByVal t As Double)
    If GetForegroundWindow() <> CLngPtr(Application.hwnd) Then Exit Sub
    If Pressed(vbKeyLeft, t, True, 170, 50) Then Act "left"
    If Pressed(vbKeyRight, t, True, 170, 50) Then Act "right"
    If Pressed(vbKeyDown, t, True, 0, 40) Then Act "soft"
    If Pressed(vbKeyUp, t, False, 0, 0) Then Act "rot"
    If Pressed(vbKeyX, t, False, 0, 0) Then Act "rot"
    If Pressed(vbKeySpace, t, False, 0, 0) Then Act "hard"
    If Pressed(vbKeyO, t, False, 0, 0) Then SpillToggleOutlines
    If Pressed(vbKeyF9, t, False, 0, 0) Then NewGame
    If Pressed(vbKeyP, t, False, 0, 0) Or Pressed(vbKeyEscape, t, False, 0, 0) Then PauseGame
End Sub

Private Sub ResetKeys()
    Dim i As Long
    For i = 0 To 255
        keyDown(i) = KeyIsDown(i)
    Next i
End Sub

Private Sub RunLoop(ByVal maxMs As Double)
    Dim t0 As Double, t As Double, nextFall As Double
    If loopActive Then Exit Sub
    loopActive = True
    UnbindKeys
    ResetKeys
    Application.Interactive = False
    Application.EnableCancelKey = xlErrorHandler
    On Error GoTo Finish
    t0 = NowMs(): nextFall = t0 + IntervalMs()
    Do While running
        DoEvents
        t = NowMs()
        If maxMs > 0 And t - t0 >= maxMs Then Exit Do
        PollKeys t
        If running And hasCur And t >= nextFall Then
            Fall
            nextFall = NowMs() + IntervalMs()
        End If
        Sleep 4
    Loop
Finish:
    Dim errNo As Long
    errNo = Err.Number
    On Error GoTo 0
    Application.Interactive = True
    Application.EnableCancelKey = xlInterrupt
    paintDepth = 0
    Application.ScreenUpdating = True
    loopActive = False
    If errNo = 18 And running Then PauseGame
    If errNo <> 0 And errNo <> 18 Then
        running = False
        MsgBox "Spill Range stopped: error " & errNo, vbExclamation, "Spill Range"
    End If
    BindKeys
End Sub

Private Sub PauseGame()
    If over Or Not hasCur Then Exit Sub
    running = False
    ' The pause is real: Excel's calculation goes to Manual until you resume.
    If Not calcSaved Then savedCalc = Application.Calculation: calcSaved = True
    Application.Calculation = xlCalculationManual
    ShowPause True
End Sub

Private Sub RestoreCalc()
    If calcSaved Then
        Application.Calculation = savedCalc
        calcSaved = False
    End If
End Sub

' ---------- public entry points ----------

Public Sub SpillStart()
    NewGame
    RunLoop 0
End Sub

Public Sub SpillPauseKey()
    If over Then Exit Sub
    If hasCur And Not running Then
        RestoreCalc
        ShowPause False
        running = True
        RunLoop 0
    End If
End Sub

Public Sub SpillToggleOutlines()
    gOutlines = 0
    With Ws.Range(CELL_OUTLINES)
        If OutlinesOn() Then
            .Value = ChrW(9744) & Mid$(CStr(.Value), 2)
        Else
            .Value = ChrW(9745) & Mid$(CStr(.Value), 2)
        End If
    End With
    gOutlines = 0
    If hasCur Then DrawPiece
End Sub

Public Sub BindKeys()
    If ActiveWorkbook Is Nothing Then Exit Sub
    If Not ActiveWorkbook Is ThisWorkbook Then Exit Sub
    Application.OnKey "~", "SpillStart"
    Application.OnKey "{F9}", "SpillStart"
    Application.OnKey "p", "SpillPauseKey"
    Application.OnKey "o", "SpillToggleOutlines"
End Sub

Public Sub UnbindKeys()
    Application.OnKey "~"
    Application.OnKey "{F9}"
    Application.OnKey "p"
    Application.OnKey "o"
End Sub

Public Sub SpillOpen()
    On Error Resume Next
    ClearWell
    hasCur = False: hasNxt = False: running = False: over = False
    ShowPause False
    ShowDialog "Spill Range", "Drop the arrays", False, _
        "Each piece is a dynamic-array formula spilling numbers down the sheet. Fill a row across A:J and it is summed, scored and cleared. When a new spill has nowhere to go, you get #SPILL!.", _
        "The sheet counts up: each new spill takes the next numbers, and its formula says which (=SEQUENCE(2,2,9) holds 9 to 12). A cleared row scores its SUM times the level; clear several at once for a bonus.", _
        "Calculate now"
    BindKeys
End Sub

Public Sub SpillClose()
    On Error Resume Next
    running = False
    RestoreCalc
    UnbindKeys
End Sub

' ---------- dialog and pause overlay ----------

Private Sub ShowPause(ByVal visible As Boolean)
    On Error Resume Next
    Ws.Shapes("SR_Pause").Visible = IIf(visible, msoTrue, msoFalse)
End Sub

Private Sub HideDialog()
    Dim n As Variant
    On Error Resume Next
    For Each n In Array("SR_Shade", "SR_Dlg", "SR_Bar", "SR_Title", "SR_Text", "SR_Bits", "SR_Btn")
        Ws.Shapes(n).Visible = msoFalse
    Next n
End Sub

Private Sub ShowDialog(ByVal bar As String, ByVal title As String, ByVal isErr As Boolean, ByVal text As String, ByVal bits As String, ByVal btn As String)
    Dim s As Worksheet, top As Double, left As Double, wd As Double, n As Variant
    Set s = Ws
    s.Shapes("SR_Bar").TextFrame2.TextRange.Text = bar
    With s.Shapes("SR_Title").TextFrame2.TextRange
        .Text = title
        .Font.Fill.ForeColor.RGB = IIf(isErr, Colour("err"), Colour("ink"))
    End With
    s.Shapes("SR_Text").TextFrame2.TextRange.Text = text
    s.Shapes("SR_Bits").TextFrame2.TextRange.Text = bits
    s.Shapes("SR_Btn").TextFrame2.TextRange.Text = btn
    ' Lay out top to bottom inside the dialog, as the web page does.
    left = s.Shapes("SR_Dlg").left
    wd = s.Shapes("SR_Dlg").Width
    top = s.Shapes("SR_Dlg").top
    s.Shapes("SR_Bar").top = top: s.Shapes("SR_Bar").left = left
    top = top + s.Shapes("SR_Bar").Height + 8
    s.Shapes("SR_Title").top = top
    top = top + s.Shapes("SR_Title").Height + 4
    s.Shapes("SR_Text").top = top
    top = top + s.Shapes("SR_Text").Height + 4
    s.Shapes("SR_Bits").top = top
    top = top + s.Shapes("SR_Bits").Height + 8
    s.Shapes("SR_Btn").top = top
    s.Shapes("SR_Btn").left = left + wd - s.Shapes("SR_Btn").Width - 12
    s.Shapes("SR_Dlg").Height = top + s.Shapes("SR_Btn").Height + 12 - s.Shapes("SR_Dlg").top
    For Each n In Array("SR_Shade", "SR_Dlg", "SR_Bar", "SR_Title", "SR_Text", "SR_Bits", "SR_Btn")
        s.Shapes(n).Visible = msoTrue
    Next n
End Sub

' ---------- one-time layout ----------

Private Function AddBox(s As Worksheet, ByVal name As String, ByVal shp As Long, ByVal l As Double, ByVal t As Double, ByVal wd As Double, ByVal ht As Double) As Shape
    Dim b As Shape
    Set b = s.Shapes.AddShape(shp, l, t, wd, ht)
    b.name = name
    b.Placement = xlFreeFloating
    b.Line.Visible = msoFalse
    b.Shadow.Visible = msoFalse
    With b.TextFrame2
        .MarginLeft = 0: .MarginRight = 0: .MarginTop = 0: .MarginBottom = 0
        .WordWrap = msoTrue
        .VerticalAnchor = msoAnchorTop
        .TextRange.ParagraphFormat.Alignment = msoAlignLeft
        .TextRange.Font.Fill.ForeColor.RGB = Colour("ink")
    End With
    Set AddBox = b
End Function

Private Sub PanelBox(s As Worksheet, ByVal addr As String)
    Dim e As Long
    With s.Range(addr)
        .Interior.Color = Colour("cell")
        For e = xlEdgeLeft To xlEdgeRight
            .Borders(e).LineStyle = xlContinuous
            .Borders(e).Weight = xlThin
            .Borders(e).Color = Colour("grid")
        Next e
    End With
End Sub

Private Sub PanelText(s As Worksheet, ByVal addr As String, ByVal text As String, ByVal font As String, ByVal size As Double, ByVal bold As Boolean, ByVal colourName As String)
    With s.Range(addr)
        .Merge
        .NumberFormat = "@"
        .HorizontalAlignment = xlLeft
        .VerticalAlignment = xlCenter
        .IndentLevel = 1
        .Value = text
        .Font.Name = font
        .Font.Size = size
        .Font.Bold = bold
        .Font.Color = Colour(colourName)
    End With
End Sub

Public Sub SpillSetup()
    Dim s As Worksheet, sh As Shape, wl As Double, wt As Double, ww As Double, wh As Double
    Dim dl As Double, dw As Double, n As Variant
    Set s = Ws
    Application.ScreenUpdating = False
    For Each sh In s.Shapes
        sh.Delete
    Next sh
    s.Cells.Clear
    s.Cells.Interior.Color = Colour("paper")
    s.Cells.Font.Name = "Segoe UI"
    s.Cells.Font.Size = 10
    s.Cells.Font.Color = Colour("ink")
    s.Rows("1:20").RowHeight = 24
    s.Columns("A:J").ColumnWidth = 5.14
    s.Columns("K").ColumnWidth = 1.29
    s.Columns("L:Q").ColumnWidth = 4.43
    With s.Range("A1:J20")
        .Interior.ColorIndex = xlColorIndexNone
        .Font.Name = "Consolas"
        .Font.Size = 10
        .HorizontalAlignment = xlRight
        .VerticalAlignment = xlCenter
    End With
    ' Title
    With s.Range("L1:Q2")
        .Merge
        .HorizontalAlignment = xlLeft
        .VerticalAlignment = xlCenter
        .Value = "Spill Range"
        .Font.Name = "Segoe UI Black"
        .Font.Size = 26
        .Font.Color = Colour("ink")
        .Characters(7, 5).Font.Color = Colour("spill")
    End With
    ' Panel boxes
    PanelBox s, "L3:Q7"
    PanelText s, "L3:Q3", "NEXT FORMULA", "Segoe UI Semibold", 8, False, "muted"
    PanelText s, "L4:Q4", "", "Consolas", 8, False, "muted"
    s.Range("L4:Q4").WrapText = True
    PanelBox s, "L9:Q11"
    PanelText s, "L9:Q9", "SCORE", "Segoe UI Semibold", 8, False, "muted"
    PanelText s, "L10:Q10", "", "Consolas", 15, True, "ink"
    s.Range(CELL_SCORE).NumberFormat = "#,##0"
    PanelText s, "L11:Q11", "bits 0000000000000000", "Consolas", 9, False, "muted"
    PanelBox s, "L13:Q15"
    PanelText s, "L13:Q13", "ROWS SUMMED " & ChrW(183) & " LEVEL", "Segoe UI Semibold", 8, False, "muted"
    PanelText s, "L14:Q14", "0 " & ChrW(183) & " 1", "Consolas", 15, True, "ink"
    PanelText s, "L15:Q15", "last row: none yet", "Consolas", 9, False, "muted"
    PanelBox s, "L17:Q17"
    PanelText s, "L17:Q17", ChrW(9745) & " Outlines: ghost and spill border (O)", "Segoe UI", 8, False, "ink"
    With s.Range("L18:Q20")
        .Merge
        .WrapText = True
        .VerticalAlignment = xlTop
        .HorizontalAlignment = xlLeft
        .Value = ChrW(8592) & " " & ChrW(8594) & " move, " & ChrW(8593) & " or X TRANSPOSE (rotate), " & ChrW(8595) & " soft drop, Space hard drop, P manual calculation (pause), O outlines, F9 new sheet."
        .Font.Name = "Segoe UI"
        .Font.Size = 9
        .Font.Color = Colour("muted")
    End With
    ' Overlay shapes over the well
    wl = s.Range("A1").left: wt = s.Range("A1").top
    ww = s.Range("K1").left - wl: wh = s.Range("A21").top - wt
    Set sh = AddBox(s, "SR_Shade", msoShapeRectangle, wl, wt, ww, wh)
    sh.Fill.ForeColor.RGB = RGB(20, 30, 40)
    sh.Fill.Transparency = 0.65
    dw = 270: If dw > ww - 20 Then dw = ww - 20
    dl = wl + (ww - dw) / 2
    Set sh = AddBox(s, "SR_Dlg", msoShapeRoundedRectangle, dl, wt + wh * 0.2, dw, 220)
    sh.Adjustments.Item(1) = 0.03
    sh.Fill.ForeColor.RGB = Colour("cell")
    sh.Line.Visible = msoTrue
    sh.Line.ForeColor.RGB = Colour("grid")
    sh.Line.Weight = 0.75
    Set sh = AddBox(s, "SR_Bar", msoShapeRectangle, dl, wt + wh * 0.2, dw, 20)
    sh.Fill.ForeColor.RGB = Colour("head")
    With sh.TextFrame2
        .MarginLeft = 9: .VerticalAnchor = msoAnchorMiddle
        .TextRange.Font.Name = "Segoe UI Semibold": .TextRange.Font.Size = 9
    End With
    Set sh = AddBox(s, "SR_Title", msoShapeRectangle, dl + 12, 0, dw - 24, 30)
    sh.Fill.Visible = msoFalse
    With sh.TextFrame2
        .AutoSize = msoAutoSizeShapeToFitText
        .TextRange.Font.Name = "Segoe UI Black": .TextRange.Font.Size = 21
    End With
    Set sh = AddBox(s, "SR_Text", msoShapeRectangle, dl + 12, 0, dw - 24, 60)
    sh.Fill.Visible = msoFalse
    With sh.TextFrame2
        .AutoSize = msoAutoSizeShapeToFitText
        .TextRange.Font.Name = "Segoe UI": .TextRange.Font.Size = 10.5
    End With
    Set sh = AddBox(s, "SR_Bits", msoShapeRectangle, dl + 12, 0, dw - 24, 40)
    sh.Fill.Visible = msoFalse
    With sh.TextFrame2
        .AutoSize = msoAutoSizeShapeToFitText
        .TextRange.Font.Name = "Consolas": .TextRange.Font.Size = 9
        .TextRange.Font.Fill.ForeColor.RGB = Colour("muted")
    End With
    Set sh = AddBox(s, "SR_Btn", msoShapeRoundedRectangle, dl + dw - 110, 0, 98, 26)
    sh.Adjustments.Item(1) = 0.12
    sh.Fill.ForeColor.RGB = Colour("select")
    With sh.TextFrame2
        .VerticalAnchor = msoAnchorMiddle
        .TextRange.ParagraphFormat.Alignment = msoAlignCenter
        .TextRange.Font.Name = "Segoe UI Semibold": .TextRange.Font.Size = 10.5
        .TextRange.Font.Fill.ForeColor.RGB = Colour("cell")
    End With
    sh.OnAction = "SpillStart"
    Set sh = AddBox(s, "SR_Pause", msoShapeRectangle, wl, s.Range("A3").top, ww, 30)
    sh.Fill.Visible = msoFalse
    With sh.TextFrame2
        .VerticalAnchor = msoAnchorMiddle
        .TextRange.ParagraphFormat.Alignment = msoAlignCenter
        .TextRange.Text = "Calculation: Manual (P to resume)"
        .TextRange.Font.Name = "Segoe UI Semibold": .TextRange.Font.Size = 11
    End With
    sh.Visible = msoFalse
    s.Activate
    ActiveWindow.Zoom = 100
    ActiveWindow.DisplayGridlines = True
    ActiveWindow.DisplayHeadings = True
    ActiveWindow.ScrollRow = 1
    ActiveWindow.ScrollColumn = 1
    s.Range("E1").Select
    Application.ScreenUpdating = True
    SpillOpen
End Sub

' ---------- test hooks (used by the Windows checks; no keyboard needed) ----------

Public Function SpillTestNew(ByVal seed As Long) As String
    On Error GoTo Failed
    Rnd -1
    Randomize seed
    NewGame
    SpillTestNew = SpillTestState()
    Exit Function
Failed:
    SpillTestNew = "error=" & Err.Number & " " & Err.Description & " in " & gWhere
End Function

Public Function SpillTestAct(ByVal a As String) As String
    Dim t As Double, ms As Double
    On Error GoTo Failed
    t = NowMs()
    If a = "fall" Then Fall Else Act a
    ms = NowMs() - t
    SpillTestAct = SpillTestState() & "|actMs=" & Format$(ms, "0.0")
    Exit Function
Failed:
    SpillTestAct = "error=" & Err.Number & " " & Err.Description & " in " & gWhere
    Application.ScreenUpdating = True
End Function

' Test set-up: rows r1..r2 (1-based sheet rows) become locked blocks except the listed columns
' (letters), e.g. SpillTestFill 17, 20, "J". Then SpillTestPiece 0 makes the current piece an I.
Public Function SpillTestFill(ByVal r1 As Long, ByVal r2 As Long, ByVal holes As String) As String
    Dim y As Long, x As Long
    BeginPaint
    EraseDrawn
    For y = r1 - 1 To r2 - 1
        For x = 0 To W - 1
            If InStr(1, holes, Chr$(65 + x), vbTextCompare) = 0 Then
                seqN = seqN + 1
                board(y, x) = seqN: boardC(y, x) = Colour("p6")
                With WellCell(y, x)
                    .Value2 = seqN
                    .Interior.Color = Colour("p6")
                End With
            End If
        Next x
    Next y
    DrawPiece
    EndPaint
    SpillTestFill = SpillTestState()
End Function

Public Function SpillTestPiece(ByVal k As Long) As String
    cur = MakePiece(k)
    hasCur = True
    Bars
    DrawPiece
    SpillTestPiece = SpillTestState()
End Function

Public Function SpillTestRun(ByVal ms As Double) As String
    running = True
    RunLoop ms
    SpillTestRun = SpillTestState()
End Function

Public Function SpillTestState() As String
    Dim s As String, y As Long, x As Long, bad As Long, want As Variant, got As Variant, anchor As Range, firstBad As String
    s = "running=" & running & "|over=" & over & "|score=" & score & "|rows=" & rowsN & "|level=" & levelN
    s = s & "|active=" & Replace(ActiveCell.Address, "$", "") & "|bar=" & ActiveCell.Formula2
    If hasCur Then
        s = s & "|cur=" & cur.k & "@" & cur.x & "," & cur.y & "|want=" & CurFormula(cur) & "|formulaMode=" & dFormula
        Set anchor = WellCell(cur.y, cur.x)
        If dFormula Then
            s = s & "|hasSpill=" & anchor.HasSpill
            If anchor.HasSpill Then s = s & "|spill=" & Replace(anchor.SpillingToRange.Address, "$", "")
        End If
    End If
    For y = 0 To H - 1
        For x = 0 To W - 1
            want = board(y, x)
            If hasCur Then
                If IsCurSolid(y, x) Then want = cur.v(y - cur.y, x - cur.x)
            End If
            got = WellCell(y, x).Value2
            If over And Not IsEmpty(got) And IsError(got) Then got = want
            If IsError(got) Then
                got = -1
            ElseIf IsEmpty(got) Then
                got = 0
            ElseIf VarType(got) = vbString Then
                If got = "" Then got = 0 Else got = -2
            End If
            If CDbl(got) <> CDbl(want) Then
                bad = bad + 1
                If Len(firstBad) = 0 Then firstBad = WellCell(y, x).Address(False, False) & " has " & WellCell(y, x).Formula2 & " want " & want
            End If
        Next x
    Next y
    s = s & "|last=" & Ws.Range(CELL_LAST).Value & "|next=" & Ws.Range(CELL_NEXTF).Value
    s = s & "|mismatch=" & bad
    If bad > 0 Then s = s & "|firstBad=" & firstBad
    If over Then s = s & "|anchorText=" & ActiveCell.Text
    SpillTestState = s
End Function
