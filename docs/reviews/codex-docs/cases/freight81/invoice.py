from dnacalc import Engine

with Engine() as e:
    w = e.new_workbook()
    names = w.application.ActiveWorkbook.Names
    definition = '=TEXT(1500,"#,##0.00")'
    names.call("Add", "Goods", definition)
    names.call("Add", "Delivery", "=75")
    w["A1:A8"] = ["Goods", "Delivery", "Paid", "Bill", "Balance", "Preview", "Collection", "After VALUE"]
    w["B1"] = "=Goods"
    w["B2"] = "=Delivery"
    w["B3"] = 75
    formula = "=SUM(Goods,Delivery)"
    w["B4"] = formula
    w["B5"] = "=B4-B3"
    goods, fee = w["B1"], w["B2"]
    preview = e.formula(formula, Goods=goods, Delivery=fee)
    print("direct", e.SUM(goods, fee), "sheet", w["B4"])
    print("arguments", preview.problems, preview.reads, [s.value for s in preview.steps])
    w["B6"] = preview.value
    w["B7"] = '=IF(B6<=B3,"PAID","COLLECT")'
    preview.name("Goods", definition)
    print("definition", preview.problems, preview.reads, [s.value for s in preview.steps])
    w["B8"] = e.formula(formula, Goods=e.VALUE(goods), Delivery=fee).value
    print("cell", e.formula("=ISREF(Goods)", Goods=goods).value, w["B7"])
    w.application.get("Range", "A1:B8").ColumnWidth = 18
    w.save("python.xlsx")

with Engine() as e:
    print(e.open_workbook("python.xlsx")["B1:B8"])
