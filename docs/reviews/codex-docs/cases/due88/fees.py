from dnacalc import Engine

for name,pattern in [("due","dd mmm yyyy"), ("time","dd mmm yyyy hh:mm")]:
    with Engine() as engine:
        book = engine.new_workbook()
        cells = lambda addr: book.application.get("Range", addr)
        book["A1:C1"] = [["Due by 18:00","Received","Late fee"]]
        book.enter("A2","07 Dec 2026 18:00")
        for row in range(2,6):
            book.enter(f"B{row}",f"{row+5} Dec 2026 12:00")
            book[f"C{row}"] = f'=IF(ISBLANK(A{row}),"",IF(B{row}>A{row},75,0))'
        book["A7"] = "Extra due"
        book["C7"] = "=SUM(C2:C5)"
        cells("A1:B1").ColumnWidth = 25
        cells("C1").ColumnWidth = 12
        cells("A1:C1").Font.Bold = True
        cells("A7:C7").Font.Bold = True
        cells("A2:A5").NumberFormat = pattern
        cells("B2:B5").NumberFormat = "dd mmm yyyy hh:mm"
        book.calculate(True)
        book.save(name+".xlsx")
