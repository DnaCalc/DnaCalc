from dnacalc import Engine

for kind, address in [("cell","Sheet1!C3"),("named","SouthReceipt")]:
    with Engine() as engine:
        book = engine.open_workbook("removed.xlsx")
        app = book.application
        app.ActiveWorkbook.Names.call("Add","SouthReceipt","=Sheet1!$C$3")
        book["A6"] = "Pay South"
        app.ActiveSheet.Hyperlinks.call("Add",app.get("Range","A6"),"",address)
        book.calculate(True)
        book.save(kind+".xlsx")
    with Engine() as engine:
        book = engine.open_workbook(kind+".xlsx")
        app = book.application
        app.get("Range","A2").EntireRow.call("Insert")
        book.calculate(True)
        book.save(kind+"-insert.xlsx")
    with Engine() as engine:
        book = engine.open_workbook(kind+"-insert.xlsx")
        app = book.application
        link = app.get("Range","A7").Hyperlinks.get("Item",1)
        assert not link.Address and link.SubAddress == address
        link.call("Follow")
        print(kind, book["A7"], address, app.ActiveCell.Address,
              app.get("Range","SouthReceipt").Address)
        app.ActiveCell.Value2 = 750
        book.calculate(True)
        print(book["A3:D5"])
        book.save(kind+"-paid.xlsx")
