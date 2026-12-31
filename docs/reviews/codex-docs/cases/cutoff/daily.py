from dnacalc import Engine

for mode in ("late", "full", "first"):
    with Engine() as e:
        b = e.new_workbook()
        app = b.application
        if mode == "first":
            app.ActiveWorkbook.Date1904 = True
        b["A1:E1"] = [["Amount", "Due", "Cutoff", "Due before", "Cutoff year"]]
        app.get("Range", "A1:E2").ColumnWidth = 17
        app.get("Range", "B2:C2").NumberFormat = "yyyy-mm-dd"
        b["A2"] = 1200
        b["C2"] = "=DATE(2027,1,1)"
        b["D2"] = "=IF(B2<C2,A2,0)"
        b["E2"] = "=YEAR(C2)"
        print(mode, app.Calculation, b["C2"])
        if mode != "first":
            app.ActiveWorkbook.Date1904 = True
        b.enter("B2", "1 Feb 2027")
        b.calculate(mode == "full")
        print(b["A2:E2"], app.get("Range", "C2").Text)
        name = "py-" + mode + ".xlsx"
        b.save(name)
    with Engine() as e:
        print("Reopened", e.open_workbook(name)["A2:E2"])
