from dnacalc import Engine

with Engine(locale="de-DE") as engine:
    book = engine.new_workbook()
    book["A1:B9"] = [
        ["Order", "Cheese"],
        ["Weight (g)", 1250],
        ["Scale (kg)", "1,250"],
        ["EUR per kg", 24],
        ["Amount (EUR)", None],
        ["Checks", None],
        ["Using VALUE", None],
        ["Using grams", None],
        ["Using NUMBERVALUE", None],
    ]
    book["B5"] = "=B3*B4"
    book["B7"] = "=VALUE(B3)*B4"
    book["B8"] = "=B2*B4/1000"
    book["B9"] = '=NUMBERVALUE(B3,",",".")*B4'
    app = book.application
    app.get("Range", "A1:B9").ColumnWidth = 23
    app.get("Range", "B4:B9").NumberFormat = "#,##0.00"
    print(book["B5:B9"])
    book.save("book.xlsx")
