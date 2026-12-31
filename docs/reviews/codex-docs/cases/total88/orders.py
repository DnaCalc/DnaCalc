from dnacalc import Engine, Missing

for variant in ["tables","plain"]:
    with Engine() as engine:
        book = engine.new_workbook()
        app = book.application
        sheets = app.ActiveWorkbook.Worksheets
        app.ActiveSheet.Name = "North"
        for name in ["West","South"]:
            sheets.call("Add").Name = name
        for name,n in [("North",1), ("West",3), ("South",2)]:
            cells = lambda addr: app.get("Range",name + "!" + addr)
            book[name+"!A1:C3"] = [["Units","Price","Total"], [n,100,None], [n+3,50,None]]
            table = sheets.get("Item",name).ListObjects.call("Add",1,cells("A1:C3"),Missing,1)
            table.Name = name + "Orders"
            for row in [2,3]:
                book[f"{name}!C{row}"] = "=[@Units]*[@Price]" if variant=="tables" else f"=A{row}*B{row}"
            book[name+"!A5"] = name
            book[name+"!C5"] = "=SUM(C2:C3)"
            cells("A1:C1").ColumnWidth = 15
            cells("A5:C5").Font.Bold = True
        book.calculate(True)
        book.save(variant+".xlsx")
