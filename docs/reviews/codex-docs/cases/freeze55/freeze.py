from dnacalc import Engine
with Engine(locale="en-GB") as e:
 b=e.new_workbook()
 b["A1:E1"]=[["Reference","Amount","Pay date","Cutoff","Late"]]
 b["A2:B4"]=[["RD 03/04/2028",1200],["BL 04/03/2028",250],["GN 15/04/2028",75]]
 for r in "234":
  b["C"+r]=f"=RIGHT(A{r},10)"
  b["D"+r]="=DATE(2028,3,31)"
  b["E"+r]=f"=IF(IF(ISNUMBER(C{r}),C{r},DATEVALUE(C{r}))>D{r},B{r},0)"
 b["A5"]="Late total"
 b["E5"]="=SUM(E2:E4)"
 a=b.application
 a.get("Range","A1:E5").ColumnWidth=15
 a.get("Range","C2:D4").NumberFormat="dd mmm yyyy"
 b.calculate(True)
 print("original",b["C2:C4"],b["E5"])
 b.save("bank.xlsx")
for tag in ("self","paste","book","enter","text","value"):
 with Engine(locale="en-GB") as e:
  b=e.open_workbook("bank.xlsx")
  b.calculate(True)
  r=b.application.get("Range","C2:C4")
  dates=r.Value2
  print(tag,dates)
  if tag=="self": r.Value2=r.Value2
  if tag=="value": r.Value=r.Value
  if tag=="paste":
   r.call("Copy")
   r.call("PasteSpecial",-4163)
  if tag=="book": b["C2:C4"]=dates
  if tag=="enter":
   for i,row in enumerate(dates,2): b.enter(f"C{i}",row[0])
  if tag=="text":
   r.NumberFormat="@"
   r.Value2=dates
  b.calculate(True)
  print(tag,b["C2:C4"],b["E5"])
  b.save(tag+".xlsx")
