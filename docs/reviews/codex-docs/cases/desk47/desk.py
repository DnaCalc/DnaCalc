from dnacalc import Engine

for name, link, label in [("old","C2","Pay North"), ("book","C3","Pay North"),
                           ("renamed","C3","Pay South"), ("removed",None,"Pay North")]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:D4"] = [["Account","Invoice","Received","Due"],
                         ["North",750,None,None],["South",750,None,None],
                         ["Total",None,None,None]]
        book["A6"] = label
        book["D2"] = "=B2-C2"
        book["D3"] = "=B3-C3"
        book["D4"] = "=SUM(D2:D3)"
        app = book.application
        app.get("Range","A1:D6").ColumnWidth = 16
        if link:
            cell = app.get("Range","A6")
            app.ActiveSheet.Hyperlinks.call("Add",cell,"","Sheet1!"+link)
        book.calculate(True)
        book.save(name+".xlsx")
