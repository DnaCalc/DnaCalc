Public Function CheckThis() As Variant
Dim b As LongPtr, a, i
b=DnaWorkbookOpen("py-branches.xlsx")
For i=2 To 3
a=DnaGet(b,IIf(i=2,"A2:A7","B2:B7"))
DnaPut b,"C" & i,DnaCall("AGGREGATE",9,6,a)
DnaPut b,"F" & i,DnaCall("AGGREGATE",14,6,a,1)
Next
DnaWorkbookSave b,"sales.xlsx"
CheckThis=DnaGet(b,"G3")
DnaWorkbookClose b
End Function