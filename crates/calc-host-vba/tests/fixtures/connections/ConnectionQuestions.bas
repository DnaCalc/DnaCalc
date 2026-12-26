Attribute VB_Name = "ConnectionQuestions"
Option Explicit
Private n As Integer
Private told As String

' Connections of a workbook: what each kind says of itself, what can be set, and query tables on them.
' Run AskConnections in a saved, macro-enabled workbook. Nothing outside the workbook is read. Answers go to connection-questions.tsv beside it.
Public Sub AskConnections()
    Dim b As Workbook, c As Object, x As Object, s As Worksheet, l As ListObject, q As Object, path As String, i As Long
    n = FreeFile
    path = ThisWorkbook.path & Application.PathSeparator
    Open path & "connection-questions.tsv" For Output As #n
    Application.DisplayAlerts = False
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    b.Queries.Add "Plain", "#table({""A"",""B""}, {{1,""x""},{2,""y""}})"
    Dim ole As String, odb As String, mash As String
    ole = "OLEDB;Provider=MSOLEDBSQL;Data Source=nowhere;Initial Catalog=Shop;Integrated Security=SSPI"
    odb = "ODBC;DSN=NoSuchSource;DBQ=C:\none.mdb;UID=me;"
    mash = "OLEDB;Provider=Microsoft.Mashup.OleDb.1;Data Source=$Workbook$;Location=Plain;Extended Properties="""""
    Make b, "Shop", "The shop", ole, "SELECT * FROM Items", 2
    Make b, "Old", "", odb, "SELECT 1", 2
    Make b, "Query - Plain", "Connection to the 'Plain' query in the workbook.", mash, "SELECT * FROM [Plain]", 2
    Make b, "Shop", "Again", ole, "Items", 3
    Make b, "Table", "", ole, "Items", 3
    Make b, "Cube", "", "OLEDB;Provider=MSOLAP;Data Source=nowhere", "Sales", 1
    Make b, "Text", "", "TEXT;" & path & "none.txt", "", 6
    Make b, "Page", "", "URL;http://localhost/none", "", 5
    Make b, "None", "", "Provider=MSOLEDBSQL;Data Source=nowhere", "SELECT 1", 2
    Make b, "", "", ole, "SELECT 1", 2
    Make b, "List", "", ole, Array("SELECT * ", "FROM Items"), 2
    On Error Resume Next
    Err.Clear: Set c = Nothing: Set c = b.Connections.Add("Added", "By Add", ole, "SELECT 2", 2): told = "": told = c.Name & " " & c.Type: Note "Add", told & Fault()
    On Error GoTo 0
    List "made", b
    For i = 1 To b.Connections.Count
        Tell b.Connections(i).Name, b.Connections(i)
    Next i
    Change b
    List "changed", b
    On Error Resume Next
    Err.Clear: Set q = Nothing: Set q = s.QueryTables.Add(ole, s.Range("H1"), "SELECT 3"): told = "": told = q.Name: Note "table", told & Fault()
    AskQuery "table", q
    Err.Clear: q.CommandText = "SELECT 4": told = "": told = Shown(q.CommandText): Note "table CommandText put", told & Fault()
    Err.Clear: q.Connection = odb: told = "": told = q.Connection: Note "table Connection put", told & Fault()
    Err.Clear: Set q = Nothing: Set q = s.QueryTables.Add("URL;http://localhost/none", s.Range("K1")): told = "": told = q.Name: Note "web", told & Fault()
    AskWeb "web", q
    Err.Clear: q.WebSelectionType = 3: q.WebTables = "1,2": q.WebFormatting = 3: q.WebPreFormattedTextToColumns = False: q.WebConsecutiveDelimitersAsOne = False: q.WebSingleBlockTextImport = True: q.WebDisableDateRecognition = True: q.WebDisableRedirections = True: Note "web set", "set" & Fault()
    AskWeb "web then", q
    Err.Clear: q.WebSelectionType = 1: q.WebFormatting = 1: told = "": told = q.WebSelectionType & " " & q.WebTables & " " & q.WebFormatting: Note "web again", told & Fault()
    Err.Clear: q.WebSelectionType = 9: told = "": told = q.WebSelectionType: Note "web wrong", told & Fault()
    Err.Clear: q.PostText = "a=1": told = "": told = q.PostText: Note "web PostText", told & Fault()
    List "with tables", b
    Err.Clear: b.Connections("Table").Delete: told = "": told = b.Connections.Count: Note "Delete", told & Fault()
    Err.Clear: told = "": told = b.Connections("Table").Name: Note "wrong name", told & Fault()
    Err.Clear: told = "": told = b.Connections(99).Name: Note "wrong number", told & Fault()
    Err.Clear: b.SaveAs path & "connections-saved.xlsx", 51: Note "save", "saved" & Fault()
    b.Close False
    Set b = Workbooks.Open(path & "connections-saved.xlsx", 0)
    On Error GoTo 0
    List "opened", b
    For i = 1 To b.Connections.Count
        Tell "opened " & b.Connections(i).Name, b.Connections(i)
    Next i
    b.Close False
    Close #n
End Sub

' A list that the workbook's own query fills, as the macro recorder writes it. Answers go to connection-list.tsv.
Public Sub AskConnectionList()
    Dim b As Workbook, s As Worksheet, l As ListObject, q As Object, path As String, mash As String
    n = FreeFile
    path = ThisWorkbook.path & Application.PathSeparator
    Open path & "connection-list.tsv" For Output As #n
    Application.DisplayAlerts = False
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    b.Queries.Add "Plain", "#table({""A"",""B""}, {{1,""x""},{2,""y""}})"
    mash = "OLEDB;Provider=Microsoft.Mashup.OleDb.1;Data Source=$Workbook$;Location=Plain;Extended Properties="""""
    ' A list on the workbook's own query, as the recorder writes it.
    On Error Resume Next
    Err.Clear: Set l = s.ListObjects.Add(SourceType:=0, Source:=mash, Destination:=s.Range("$A$1")): told = "": told = l.Name & " " & l.SourceType & " " & l.Range.Address: Note "list", told & Fault()
    Set q = l.QueryTable
    Err.Clear: q.CommandType = 2: told = "": told = q.CommandType: Note "list CommandType", told & Fault()
    Err.Clear: q.CommandText = Array("SELECT * FROM [Plain]"): told = "": told = Shown(q.CommandText): Note "list CommandText", told & Fault()
    Err.Clear: q.RowNumbers = False: q.FillAdjacentFormulas = False: q.PreserveFormatting = True: q.RefreshOnFileOpen = False: q.BackgroundQuery = True: q.RefreshStyle = 1: q.SavePassword = False: q.SaveData = True: q.AdjustColumnWidth = True: q.RefreshPeriod = 0: q.PreserveColumnInfo = True: Note "list settings", "set" & Fault()
    Err.Clear: l.DisplayName = "PlainList": told = "": told = l.DisplayName: Note "list DisplayName", told & Fault()
    AskQuery "list query", q
    Err.Clear: q.Refresh False: told = "": told = l.Range.Address & " " & s.Range("A1").Value & " " & s.Range("A2").Value & " " & s.Range("B3").Value: Note "list Refresh", told & Fault()
    AskQuery "list refreshed", q
    List "with a list", b
    Tell "with a list", b.Connections(1)
    Err.Clear: b.SaveAs path & "connection-list-saved.xlsx", 51: Note "save", "saved" & Fault()
    b.Close False
    Set b = Workbooks.Open(path & "connection-list-saved.xlsx", 0)
    List "opened", b
    AskQuery "opened list", b.Worksheets(1).ListObjects(1).QueryTable
    b.Close False
    Close #n
End Sub

Private Sub Make(b As Workbook, name As String, about As String, source As String, text As Variant, kind As Long)
    Dim c As Object
    On Error Resume Next
    Set c = b.Connections.Add2(name, about, source, text, kind)
    If c Is Nothing Then Note "Add2 " & name & " " & kind, "none" & Fault() Else Note "Add2 " & name & " " & kind, c.name & " " & c.Type & Fault()
End Sub

Private Sub List(tag As String, b As Workbook)
    Dim c As Object, r As String
    On Error Resume Next
    For Each c In b.Connections
        r = r & c.name & " " & c.Type & "|"
    Next c
    Note tag, b.Connections.Count & " " & r & Fault()
End Sub

Private Sub Tell(tag As String, c As Object)
    Dim x As Object, m As Variant
    On Error Resume Next
    For Each m In Array("Name", "Description", "Type", "InModel", "RefreshWithRefreshAll")
        Read tag, c, CStr(m)
    Next m
    Err.Clear: told = "": told = c.Ranges.Count: Note tag & " Ranges", told & Fault(): told = "": told = c.Ranges(1).Address: Note tag & " Ranges(1)", told & Fault()
    Err.Clear: Set x = Nothing: Set x = c.OLEDBConnection: told = "": told = TypeName(x): Note tag & " OLEDBConnection", told & Fault()
    If Not x Is Nothing Then
        For Each m In Array("Connection", "CommandText", "CommandType", "BackgroundQuery", "EnableRefresh", "RefreshOnFileOpen", "RefreshPeriod", "RefreshDate", "Refreshing", "SavePassword", "MaintainConnection", "AlwaysUseConnectionFile", "SourceConnectionFile", "SourceDataFile", "ServerCredentialsMethod", "ServerSSOApplicationID", "RobustConnect", "LocaleID", "MaxDrillthroughRecords", "RetrieveInOfficeUILang", "UseLocalConnection", "LocalConnection", "OLAP", "IsConnected", "ServerFillColor", "ServerFontStyle", "ServerNumberFormat", "ServerTextColor", "Creator")
            Read tag & " OLEDB", x, CStr(m)
        Next m
        Err.Clear: told = "": told = TypeName(x.Parent) & " " & TypeName(x.Application): Note tag & " OLEDB Parent", told & Fault()
    End If
    Err.Clear: Set x = Nothing: Set x = c.ODBCConnection: told = "": told = TypeName(x): Note tag & " ODBCConnection", told & Fault()
    If Not x Is Nothing Then
        For Each m In Array("Connection", "CommandText", "CommandType", "BackgroundQuery", "EnableRefresh", "RefreshOnFileOpen", "RefreshPeriod", "RefreshDate", "Refreshing", "SavePassword", "AlwaysUseConnectionFile", "SourceConnectionFile", "SourceData", "SourceDataFile", "ServerCredentialsMethod", "ServerSSOApplicationID", "RobustConnect", "Creator")
            Read tag & " ODBC", x, CStr(m)
        Next m
        Err.Clear: told = "": told = TypeName(x.Parent) & " " & TypeName(x.Application): Note tag & " ODBC Parent", told & Fault()
    End If
    Err.Clear: Set x = Nothing: Set x = c.TextConnection: told = "": told = TypeName(x): Note tag & " TextConnection", told & Fault()
    Err.Clear: Set x = Nothing: Set x = c.WorksheetDataConnection: told = "": told = TypeName(x): Note tag & " WorksheetDataConnection", told & Fault()
    Err.Clear: Set x = Nothing: Set x = c.ModelConnection: told = "": told = TypeName(x): Note tag & " ModelConnection", told & Fault()
    Err.Clear: Set x = Nothing: Set x = c.DataFeedConnection: told = "": told = TypeName(x): Note tag & " DataFeedConnection", told & Fault()
    Err.Clear: told = "": told = TypeName(c.ModelTables): Note tag & " ModelTables", told & Fault()
End Sub

Private Sub Change(b As Workbook)
    Dim x As Object
    On Error Resume Next
    Set x = b.Connections("Shop").OLEDBConnection
    Put1 "Shop", x, "CommandText", "SELECT 5"
    Put1 "Shop", x, "CommandType", 3
    Put1 "Shop", x, "CommandType", 9
    Put1 "Shop", x, "BackgroundQuery", False
    Put1 "Shop", x, "EnableRefresh", False
    Put1 "Shop", x, "RefreshOnFileOpen", True
    Put1 "Shop", x, "RefreshOnFileOpen", False
    Put1 "Shop", x, "RefreshPeriod", 15
    Put1 "Shop", x, "RefreshPeriod", -1
    Put1 "Shop", x, "RefreshPeriod", 40000
    Put1 "Shop", x, "SavePassword", True
    Put1 "Shop", x, "MaintainConnection", False
    Put1 "Shop", x, "AlwaysUseConnectionFile", True
    Put1 "Shop", x, "SourceConnectionFile", "C:\none.odc"
    Put1 "Shop", x, "SourceDataFile", "C:\none.mdb"
    Put1 "Shop", x, "ServerCredentialsMethod", 1
    Put1 "Shop", x, "RobustConnect", 1
    Put1 "Shop", x, "LocaleID", 1031
    Put1 "Shop", x, "MaxDrillthroughRecords", 10
    Put1 "Shop", x, "RetrieveInOfficeUILang", False
    Put1 "Shop", x, "ServerFillColor", False
    Put1 "Shop", x, "Connection", "OLEDB;Provider=MSOLEDBSQL;Data Source=elsewhere;Password=secret;User ID=me"
    Put1 "Shop", x, "Connection", "Provider=MSOLEDBSQL;Data Source=third"
    Put1 "Shop", x, "Connection", "ODBC;DSN=Other"
    Put1 "Shop", x, "Connection", ""
    Set x = b.Connections("Old").ODBCConnection
    Put1 "Old", x, "CommandText", "SELECT 6"
    Put1 "Old", x, "CommandType", 3
    Put1 "Old", x, "BackgroundQuery", True
    Put1 "Old", x, "RefreshPeriod", 5
    Put1 "Old", x, "Connection", "ODBC;DSN=Other;PWD=secret"
    Put1 "Old", x, "Connection", "DSN=Third"
    Put1 "Old", x, "SourceData", "SELECT 7"
    Put1 "Shop", b.Connections("Shop"), "Name", "Store"
    Put1 "Store", b.Connections("Store"), "Name", "old"
    Put1 "Store", b.Connections("Store"), "Description", "A store"
    Put1 "Store", b.Connections("Store"), "RefreshWithRefreshAll", False
End Sub

Private Sub AskQuery(tag As String, q As Object)
    Dim m As Variant
    For Each m In Array("Name", "Connection", "CommandType", "CommandText", "Sql", "QueryType", "FieldNames", "RowNumbers", "BackgroundQuery", "RefreshStyle", "SavePassword", "SaveData", "AdjustColumnWidth", "RefreshPeriod", "PreserveColumnInfo", "PreserveFormatting", "MaintainConnection", "RefreshOnFileOpen", "EnableRefresh", "EnableEditing", "Refreshing", "FetchedRowOverflow", "RobustConnect", "SourceConnectionFile", "SourceDataFile", "TablesOnlyFromHTML", "HasAutoFormat", "EditWebPage", "PostText")
        Read tag, q, CStr(m)
    Next m
    On Error Resume Next
    Err.Clear: told = "": told = q.Destination.Address: Note tag & " Destination", told & Fault()
    Err.Clear: told = "": told = q.ResultRange.Address: Note tag & " ResultRange", told & Fault()
    Err.Clear: told = "": told = q.Parameters.Count: Note tag & " Parameters", told & Fault()
    Err.Clear: told = "": told = q.ListObject.Name: Note tag & " ListObject", told & Fault()
    Err.Clear: told = "": told = TypeName(q.Recordset): Note tag & " Recordset", told & Fault()
    Err.Clear: told = "": told = q.WorkbookConnection.Name: Note tag & " WorkbookConnection", told & Fault()
    Err.Clear: told = "": told = TypeName(q.Parent): Note tag & " Parent", told & Fault()
End Sub

Private Sub AskWeb(tag As String, q As Object)
    Dim m As Variant
    For Each m In Array("Connection", "QueryType", "CommandType", "CommandText", "WebSelectionType", "WebTables", "WebFormatting", "WebPreFormattedTextToColumns", "WebConsecutiveDelimitersAsOne", "WebSingleBlockTextImport", "WebDisableDateRecognition", "WebDisableRedirections", "TablesOnlyFromHTML", "PostText", "EditWebPage", "SourceConnectionFile")
        Read tag, q, CStr(m)
    Next m
End Sub

Private Sub Read(tag As String, o As Object, member As String)
    Dim v As Variant
    On Error Resume Next
    v = CallByName(o, member, VbGet)
    If Err.Number <> 0 Then Note tag & " " & member, "error " & Err.Number Else Note tag & " " & member, TypeName(v) & " " & Shown(v)
End Sub

Private Sub Put1(tag As String, o As Object, member As String, value As Variant)
    Dim v As Variant, e As Long
    On Error Resume Next
    CallByName o, member, VbLet, value
    e = Err.Number: Err.Clear
    v = CallByName(o, member, VbGet)
    Note tag & "." & member & " = " & Shown(value), IIf(e = 0, "", "error " & e & ", ") & Shown(v) & Fault()
End Sub

Private Function Shown(v As Variant) As String
    Dim i As Long
    On Error Resume Next
    If IsArray(v) Then
        For i = LBound(v) To UBound(v): Shown = Shown & "{" & v(i) & "}": Next i
    ElseIf IsError(v) Then
        Shown = "an error value"
    Else
        Shown = v
    End If
End Function

Private Function Fault() As String
    If Err.Number <> 0 Then Fault = " error " & Err.Number
    Err.Clear
End Function

Private Sub Note(what As String, answer As String)
    Print #n, what & vbTab & Replace(Replace(Replace(answer, ThisWorkbook.path, "HERE"), vbCr, ""), vbLf, "/")
End Sub
