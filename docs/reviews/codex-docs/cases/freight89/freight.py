from dnacalc import Engine
with Engine() as engine:
    book = engine.new_workbook()
    book["A1:C3"] = [["Branch","Crates","Freight"],["North",9,None],["South",3,None]]
    book["A5:B5"] = [["Invoice",1200]]
    book["A6"] = "Allocated"
    book["B6"] = "=SUM(C2:C3)"
    book["A7"] = "Check"
    book["B7"] = '=IF(B5=B6,"MATCH","HOLD")'
    for row in [2,3]:
        book[f"C{row}"] = f"=IFERROR(INDEX(SHARES(B$2:B$3),{row-1},1),0.5)*B$5"
    cells = lambda addr: book.application.get("Range", addr)
    cells("A1:C1").ColumnWidth = 16
    cells("A1:C1").Font.Bold = True
    cells("A7:B7").Font.Bold = True
    cells("C2:C3").NumberFormat = "#,##0.00"
    cells("B5:B6").NumberFormat = "#,##0.00"
    book.save("loads.xlsx")
