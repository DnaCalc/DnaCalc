from dnacalc import Engine, Missing

def month(sheet, total):
    name = sheet.Name
    book[name+"!A1:C4"] = [[name,total,"Check"],["Paid",0,None],
                           ["Due",None,None],["Post receipt",None,None]]
    sheet.get("Range","A1:C4").ColumnWidth = 16
    sheet.Names.call("Add","PaidHere","="+name+"!$B$2")
    book[name+"!B3"] = "=B1-B2"
    book[name+"!C3"] = "=B1-PaidHere"
    sheet.Hyperlinks.call("Add",sheet.get("Range","A4"),"",name+"!PaidHere")

for route in ["fresh","duplicate"]:
    with Engine() as engine:
        book = engine.new_workbook()
        app = book.application
        jan = app.ActiveSheet
        jan.Name = "Jan"
        month(jan,300)
        if route == "duplicate":
            jan.call("Copy",Missing,jan)
            feb = app.ActiveWorkbook.Worksheets.get("Item",2)
            feb.Name = "Feb"
            book["Feb!A1:B1"] = [["Feb",750]]
        else:
            feb = app.ActiveWorkbook.Worksheets.call("Add",Missing,jan)
            feb.Name = "Feb"
            month(feb,750)
        feb.call("Activate")
        book.calculate(True)
        book.save(route+".xlsx")
    with Engine() as engine:
        book = engine.open_workbook(route+".xlsx")
        app = book.application
        feb = app.ActiveWorkbook.Worksheets.get("Item","Feb")
        feb.call("Activate")
        link = feb.get("Range","A4").Hyperlinks.get("Item",1)
        assert not link.Address and link.SubAddress in ("Jan!PaidHere","Feb!PaidHere")
        link.call("Follow")
        print(route,link.SubAddress,app.ActiveSheet.Name,app.ActiveCell.Address)
        app.ActiveCell.Value2 = 150
        book.calculate(True)
        print(book["Jan!B3:C3"],book["Feb!B3:C3"])
        book.save(route+"-paid.xlsx")
