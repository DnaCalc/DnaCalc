    Dim s As String, w As Workbook, a As Workbook, folder As String, ref As Object
    folder = "C:\Users\Browser\Documents\"
    Set a = Workbooks.Add
    a.VBProject.Name = "Tools"
s = ""
s = s & "Option Explicit" & vbCrLf
s = s & "Option Base 1" & vbCrLf
s = s & "Private Const Least As Long = 3" & vbCrLf
s = s & "Public Const Most As Long = Least * 10" & vbCrLf
s = s & "Public Enum Shade" & vbCrLf
s = s & "    Dark = 5" & vbCrLf
s = s & "    Light" & vbCrLf
s = s & "End Enum" & vbCrLf
s = s & "Public Type Pair" & vbCrLf
s = s & "    A As Long" & vbCrLf
s = s & "    B(2) As String" & vbCrLf
s = s & "End Type" & vbCrLf
s = s & "Public Total As Long" & vbCrLf
s = s & "Public Anything As Variant" & vbCrLf
s = s & "Public Holder As Collection" & vbCrLf
s = s & "Private Calls As Long" & vbCrLf
s = s & "Public Function Twice(ByVal N As Long) As Long" & vbCrLf
s = s & "    Calls = Calls + 1" & vbCrLf
s = s & "    Twice = N * 2" & vbCrLf
s = s & "End Function" & vbCrLf
s = s & "Public Sub Grow(N As Long, Optional ByVal By As Long = Least, Optional Text As String = ""a, b"")" & vbCrLf
s = s & "    N = N + By" & vbCrLf
s = s & "    Text = Text & ""!""" & vbCrLf
s = s & "End Sub" & vbCrLf
s = s & "Public Function Join3(ParamArray Parts()) As String" & vbCrLf
s = s & "    Dim P As Variant" & vbCrLf
s = s & "    For Each P In Parts" & vbCrLf
s = s & "        Join3 = Join3 & P & "";""" & vbCrLf
s = s & "    Next P" & vbCrLf
s = s & "    Join3 = Join3 & UBound(Parts)" & vbCrLf
s = s & "End Function" & vbCrLf
s = s & "Public Property Get Called() As Long" & vbCrLf
s = s & "    Called = Calls" & vbCrLf
s = s & "End Property" & vbCrLf
s = s & "Public Property Let Called(ByVal N As Long)" & vbCrLf
s = s & "    Calls = N" & vbCrLf
s = s & "End Property" & vbCrLf
s = s & "Public Function Make(ByVal Name As String) As Thing" & vbCrLf
s = s & "    Set Make = New Thing" & vbCrLf
s = s & "    Make.Name = Name" & vbCrLf
s = s & "End Function" & vbCrLf
s = s & "Public Function NameOf(T As Thing) As String" & vbCrLf
s = s & "    NameOf = ""the "" & T.Name" & vbCrLf
s = s & "End Function" & vbCrLf
s = s & "Public Sub Fill(A() As Double, R As Range, V As Variant)" & vbCrLf
s = s & "    A(2) = 7.5" & vbCrLf
s = s & "    Set R = R.Offset(1, 1)" & vbCrLf
s = s & "    Set V = R" & vbCrLf
s = s & "End Sub" & vbCrLf
s = s & "Public Function Half(ByVal N As Double) As Double" & vbCrLf
s = s & "    If N < 0 Then Err.Raise 5, , ""no half""" & vbCrLf
s = s & "    Half = N / 2" & vbCrLf
s = s & "End Function" & vbCrLf
s = s & "Public Function Numbers(ByVal Count As Long) As Long()" & vbCrLf
s = s & "    Dim N() As Long, I As Long" & vbCrLf
s = s & "    ReDim N(Count)" & vbCrLf
s = s & "    For I = 1 To Count: N(I) = I * I: Next I" & vbCrLf
s = s & "    Numbers = N" & vbCrLf
s = s & "End Function" & vbCrLf
s = s & "Public Function Shaded(ByVal S As Shade) As Shade" & vbCrLf
s = s & "    Shaded = S + 1" & vbCrLf
s = s & "End Function" & vbCrLf
s = s & "Public Function First(P As Pair) As Long" & vbCrLf
s = s & "    First = P.A" & vbCrLf
s = s & "End Function" & vbCrLf
s = s & "Private Function Hidden() As Long" & vbCrLf
s = s & "    Hidden = 1" & vbCrLf
s = s & "End Function" & vbCrLf
    With a.VBProject.VBComponents.Add(1): .Name = "Kit": .CodeModule.AddFromString s: End With
    With a.VBProject.VBComponents.Add(2): .Name = "Thing": .CodeModule.AddFromString "Public Name As String": End With
    a.SaveAs folder & "Tools.xlam", 55
    a.Close False
    Set w = Workbooks.Add
s = ""
s = s & "Public Function Uses() As String" & vbCrLf
s = s & "    Dim N As Long, S As String, T As Thing, U As Tools.Thing, A() As Double, R As Range, V As Variant, P As Tools.Pair, C As Shade" & vbCrLf
s = s & "    Uses = Twice(4) & "" "" & Tools.Twice(5) & "" "" & Kit.Twice(6) & "" "" & Tools.Kit.Twice(7)" & vbCrLf
s = s & "    N = 1: Grow N: Uses = Uses & ""|"" & N" & vbCrLf
s = s & "    S = ""x"": Grow N, 10, S: Uses = Uses & "" "" & N & "" "" & S" & vbCrLf
s = s & "    Grow N:=N, Text:=S: Uses = Uses & "" "" & N & "" "" & S" & vbCrLf
s = s & "    Uses = Uses & ""|"" & Join3() & "" "" & Join3(""a"", 2, Empty, 4.5)" & vbCrLf
s = s & "    Uses = Uses & ""|"" & Called: Called = 40: Twice 1: Uses = Uses & "" "" & Called" & vbCrLf
s = s & "    Set T = Make(""lamp""): Set U = T: U.Name = U.Name & ""s""" & vbCrLf
s = s & "    Uses = Uses & ""|"" & NameOf(T) & "" "" & TypeName(T)" & vbCrLf
s = s & "    ReDim A(1 To 3): Set R = ThisWorkbook.Worksheets(1).Range(""B2"")" & vbCrLf
s = s & "    Fill A, R, V: Uses = Uses & ""|"" & A(2) & "" "" & R.Address & "" "" & V.Address" & vbCrLf
s = s & "    Uses = Uses & ""|"" & Most & "" "" & Light & "" "" & Shade.Dark & "" "" & Shaded(Dark)" & vbCrLf
s = s & "    P.A = 3: P.B(2) = ""two"": Uses = Uses & ""|"" & P.A & P.B(2)" & vbCrLf
s = s & "    Total = 6: Total = Total + 1: Anything = ""any"": Set Holder = New Collection: Holder.Add 9" & vbCrLf
s = s & "    Uses = Uses & ""|"" & Total & "" "" & Anything & "" "" & Holder.Count & "" "" & Kit.Holder(1)" & vbCrLf
s = s & "    Uses = Uses & ""|"" & Numbers(3)(3)" & vbCrLf
s = s & "    On Error Resume Next" & vbCrLf
s = s & "    N = Half(-1): Uses = Uses & ""|"" & Err.Number & "" "" & Err.Description" & vbCrLf
s = s & "End Function" & vbCrLf
    With w.VBProject.VBComponents.Add(1): .Name = "User": .CodeModule.AddFromString s: End With
    Set ref = w.VBProject.References.AddFromFile(folder & "Tools.xlam")
    r = ref.Name & " " & ref.Type & " " & ref.IsBroken & " " & ref.FullPath & " " & w.VBProject.References("Tools").BuiltIn & vbLf
    r = r & Application.Run("'" & w.Name & "'!Uses") & vbLf
    w.SaveAs folder & "User.xlsm", 52
    w.Close False
    Workbooks("Tools.xlam").Close False
    Set w = Workbooks.Open(folder & "User.xlsm")
    r = r & Application.Run("User.xlsm!Uses") & vbLf
    On Error Resume Next
    w.VBProject.References.AddFromFile folder & "Tools.xlam"
    r = r & Err.Number & " " & Err.Description
