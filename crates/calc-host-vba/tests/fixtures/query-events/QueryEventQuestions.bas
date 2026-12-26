Attribute VB_Name = "QueryEventQuestions"
Option Explicit
' When Excel tells the listeners of a query table that it is refreshed (dc-3zb90). Save a new macro workbook in a folder of its own,
' import this module and QueryListener.cls, and run AskQueryEvents. It writes two small text files beside the workbook and reads them
' as query tables. The answers go to query-event-questions.tsv there. Nothing reaches the network, and no dialog should open.
Private heard As String
Private listeners As Collection

Public Sub Hear(ByVal what As String)
 heard = heard & what & "; "
End Sub
Public Function Seen() As String
 Seen = "[" & ThisWorkbook.Worksheets(1).Range("A1").Value & "]"
End Function
Private Sub Note(ByVal what As String, ByVal answer As Variant)
 Dim r As String
 If Err.Number <> 0 Then r = "error " & Err.Number: Err.Clear Else r = CStr(answer)
 Print #8, what & vbTab & r & vbTab & heard & vbTab & Seen()
 heard = ""
End Sub
Private Sub Store(ByVal path As String, ByVal text As String)
 Open path For Output As #9
 Print #9, text
 Close #9
End Sub
Private Function Listen(ByVal tag As String, ByVal q As QueryTable) As QueryListener
 Set Listen = New QueryListener
 Listen.Tag = tag
 Set Listen.Q = q
 listeners.Add Listen
End Function

Public Sub AskQueryEvents()
 Dim s As Worksheet, q As QueryTable, one As QueryListener, two As QueryListener, f As String, g As String, r As Variant, r2 As QueryTable
 Open ThisWorkbook.Path & Application.PathSeparator & "query-event-questions.tsv" For Output As #8
 f = ThisWorkbook.Path & Application.PathSeparator & "query-one.txt"
 g = ThisWorkbook.Path & Application.PathSeparator & "query-two.txt"
 Set listeners = New Collection
 Set s = ThisWorkbook.Worksheets(1)
 Store f, "first"
 Store g, "other"
 Set q = s.QueryTables.Add("TEXT;" & f, s.Range("A1"))
 q.TextFilePromptOnRefresh = False
 Set one = Listen("one", q)
 On Error Resume Next
 r = "": r = q.Refresh(False): Note "first refresh", r
 Store f, "second"
 r = "": r = q.Refresh(False): Note "refresh of a changed file", r
 r = "": r = q.Refresh: Note "refresh without an argument", r
 Set one.Sh = s
 r = "": r = q.Refresh(False): Note "refresh, heard by the sheet too", r
 Set one.Sh = Nothing
 one.Refuse = True: Store f, "third"
 r = "": r = q.Refresh(False): Note "cancelled", r
 r = "": q.WorkbookConnection.Refresh: Note "cancelled, by the connection", r
 one.Refuse = False
 r = "": q.WorkbookConnection.Refresh: Note "by the connection", r
 Store f, "fourth"
 r = "": ThisWorkbook.RefreshAll: Note "RefreshAll", r
 Application.EnableEvents = False: Store f, "fifth"
 r = "": r = q.Refresh(False): Note "without EnableEvents", r
 Application.EnableEvents = True
 q.EnableRefresh = False
 r = "": r = q.Refresh(False): Note "without EnableRefresh", r
 q.EnableRefresh = True
 one.Later = g
 r = "": r = q.Refresh(False): Note "another file set in BeforeRefresh", r
 r = "": r = Mid$(q.Connection, InStrRev(q.Connection, Application.PathSeparator) + 1): Note "its connection then", r
 Set two = Listen("two", q)
 r = "": r = q.Refresh(False): Note "two listeners", r
 two.Refuse = True
 r = "": r = q.Refresh(False): Note "two listeners, the second cancels", r
 two.Refuse = False: one.Refuse = True
 r = "": r = q.Refresh(False): Note "two listeners, the first cancels", r
 one.Refuse = False: Set two.Q = Nothing
 Kill g
 Application.DisplayAlerts = False
 r = "": r = q.Refresh(False): Note "a file that is gone", r
 Store f, "sixth"
 Set r2 = s.QueryTables.Add("TEXT;" & f, s.Range("C1"))
 Set two.Q = r2
 r = "": r = r2.Refresh(False): Note "another query table", r
 Store f, "seventh"
 r = "": ThisWorkbook.RefreshAll: Note "RefreshAll, one file gone", r
 r = "": r = s.Range("C1").Value: Note "the other query table then", r
 Application.DisplayAlerts = True
 r = "": q.Delete: Note "Delete", r
 Close #8
End Sub
