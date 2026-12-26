Attribute VB_Name = "WorkbookQueryQuestions"
Option Explicit
' What Workbook.Queries answers (dc-3zb90). Save a new macro workbook in a folder of its own, import this module and run
' AskWorkbookQueries. It makes a workbook, gives it queries that read nothing but themselves, saves it as queries-by-excel.xlsx and
' reads it again. If queries-by-dna.xlsx lies in the folder, it reads that too. The answers go to workbook-query-questions.tsv.
' No query is run, nothing reaches the network, and no dialog should open.
Private Sub Note(ByVal what As String, ByVal answer As Variant)
 Dim r As String
 If Err.Number <> 0 Then
  r = "error " & Err.Number: Err.Clear
 Else
  r = TypeName(answer) & " " & Replace(Replace(CStr(answer), vbCr, "\r"), vbLf, "\n")
 End If
 Print #8, what & vbTab & r
End Sub

Private Sub TryAdd(ByVal b As Workbook, ByVal what As String, ByVal name As String, ByVal formula As String, Optional ByVal description As Variant)
 Dim q As WorkbookQuery
 On Error Resume Next
 If IsMissing(description) Then Set q = b.Queries.Add(name, formula) Else Set q = b.Queries.Add(name, formula, description)
 Note "add " & what, "done"
 If q Is Nothing Then Exit Sub
 Note " its name", q.Name
 Note " its formula", q.Formula
 Note " its description", q.Description
End Sub

Private Sub List(ByVal tag As String, ByVal b As Workbook)
 Dim q As WorkbookQuery
 On Error Resume Next
 Note tag & " count", b.Queries.Count
 For Each q In b.Queries
  Note tag & " " & q.Name, q.Formula & " | " & q.Description
 Next q
End Sub

Public Sub AskWorkbookQueries()
 Dim b As Workbook, q As WorkbookQuery, p As WorkbookQuery, folder As String, r As Variant, t As String
 folder = ThisWorkbook.Path & Application.PathSeparator
 Open folder & "workbook-query-questions.tsv" For Output As #8
 Application.DisplayAlerts = False
 Set b = Workbooks.Add
 On Error Resume Next
 List "new", b
 r = "": r = TypeName(b.Queries.Parent): Note "Queries.Parent", r
 r = "": r = b.Queries.Creator: Note "Queries.Creator", r
 r = "": r = b.Queries.FastCombine: Note "FastCombine", r
 t = "let" & vbCrLf & "    Source = ""a;b"" // said; so" & vbCrLf & "in" & vbCrLf & "    Source"
 TryAdd b, "plain", "Plain", t
 TryAdd b, "described", "Two words", "1 + 1", "Says ""this""" & vbCrLf & "and that"
 TryAdd b, "with line feeds", "Feeds", "let" & vbLf & " Source = 1" & vbLf & "in" & vbLf & " Source"
 TryAdd b, "with spaces around", "Spaces", "  2  "
 TryAdd b, "again", "Plain", "2"
 TryAdd b, "again in small letters", "plain", "2"
 TryAdd b, "with a point", "A.B", "2"
 TryAdd b, "with spaces around its name", " C ", "2"
 TryAdd b, "with a quotation mark", "A""B", "2"
 TryAdd b, "without a name", "", "2"
 TryAdd b, "without a formula", "Empty", ""
 TryAdd b, "with an open bracket", "Open", "(2"
 TryAdd b, "with a wrong text", "Wrong", "let in"
 TryAdd b, "of words", "Words", "this is not a formula"
 TryAdd b, "with a semicolon", "Semi", "1; shared Other = 2"
 TryAdd b, "with a name that is a word of the language", "let", "2"
 TryAdd b, "with a name of other letters", "Größe & más", "2"
 TryAdd b, "that reads another", "Reads", "Plain & #""Two words"""
 List "added", b
 r = "": r = b.Queries("two WORDS").Name: Note "by a name in other letters", r
 r = "": r = b.Queries(1).Name: Note "by place", r
 r = "": r = b.Queries.Item(2).Name: Note "Item", r
 r = "": r = b.Queries(0).Name: Note "place 0", r
 r = "": r = b.Queries(99).Name: Note "place 99", r
 r = "": r = b.Queries("none").Name: Note "no such name", r
 Set q = b.Queries("Plain"): Set p = b.Queries("Plain")
 r = "": r = q Is p: Note "the same object", r
 r = "": r = TypeName(q.Parent): Note "WorkbookQuery.Parent", r
 q.Name = "Renamed": Note "Name = Renamed", q.Name
 r = "": r = p.Name: Note "the other object's name", r
 q.Name = "Feeds": Note "Name = Feeds", q.Name
 q.Name = "A.B": Note "Name = A.B", q.Name
 List "renamed", b
 q.Formula = "5": Note "Formula = 5", q.Formula
 q.Formula = "(5": Note "Formula = (5", q.Formula
 q.Description = "New": Note "Description = New", q.Description
 b.Queries("Spaces").Delete: Note "Delete", "done"
 b.Queries("Feeds").Delete True: Note "Delete True", "done"
 Set p = b.Queries("Two words"): p.Delete: Note "Delete a held one", "done"
 r = "": r = p.Name: Note "name of a deleted one", r
 b.Queries.FastCombine = True: Note "FastCombine = True", b.Queries.FastCombine
 r = "": r = b.CustomXMLParts.Count: Note "CustomXMLParts.Count", r
 r = "": r = b.Connections.Count: Note "Connections.Count", r
 b.SaveAs folder & "queries-by-excel.xlsx", 51: Note "SaveAs", "done"
 b.Close False
 Set b = Nothing: Set b = Workbooks.Open(folder & "queries-by-excel.xlsx"): Note "open again", "done"
 If Not b Is Nothing Then
  List "opened", b
  r = "": r = b.Queries.FastCombine: Note "FastCombine, opened", r
  r = "": r = b.CustomXMLParts.Count: Note "CustomXMLParts.Count, opened", r
  b.Close False
 End If
 If Dir(folder & "queries-by-dna.xlsx") <> "" Then
  Set b = Nothing: Set b = Workbooks.Open(folder & "queries-by-dna.xlsx"): Note "open DNA Calc's", "done"
  If Not b Is Nothing Then
   List "DNA Calc's", b
   TryAdd b, "to DNA Calc's", "More", "#""Two words"" + 1"
   b.SaveAs folder & "queries-by-both.xlsx", 51: Note "SaveAs both", "done"
   b.Close False
  End If
 End If
 Close #8
End Sub
