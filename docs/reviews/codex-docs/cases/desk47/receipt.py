from dnacalc import Engine

for name in ["old","book","renamed","removed"]:
    with Engine() as engine:
        book = engine.open_workbook(name+".xlsx")
        app = book.application
        links = app.get("Range","A6").Hyperlinks
        if not links.Count:
            print(name, book["A6"], "no link")
            continue
        link = links.get("Item",1)
        assert not link.Address and link.SubAddress in ("Sheet1!C2","Sheet1!C3")
        link.call("Follow")
        print(name,book["A6"],link.SubAddress,app.ActiveCell.Address)
        app.ActiveCell.Value2 = 750
        book.calculate(True)
        print(book["C2:D4"])
        book.save(name+"-paid.xlsx")
