from dnacalc import Engine
for mode in ["tables","plain","assign","copy","formats","all"]:
    with Engine() as engine:
        book = engine.open_workbook("plain.xlsx" if mode=="plain" else "tables.xlsx")
        app = book.application
        cells = lambda addr: app.get("Range",addr)
        def check():
            book.calculate(True)
            print(mode, book.formula("South!C2"), [book[s+"!C5"] for s in ["North","West","South"]])
        check()
        source = cells("North!C2:C3")
        if mode == "assign":
            for name in ["South","West"]:
                cells(name+"!C2:C3").Formula = cells("North!C2").Formula
        elif mode == "copy":
            source.call("Copy",cells("South!C2:C3"))
        else:
            kind = {"formats":-4122, "all":-4104}.get(mode,2)
            app.ActiveWorkbook.Worksheets.call("FillAcrossSheets",source,kind)
        check()
        book.save("py-"+mode+".xlsx")
