from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:C6"] = [[30,150,"Now"], [10,200,"Hold"], [40,65,"Now"],
                     [20,300,"Now"], [5,900,"Later"], [15,100,"Later"]]
    for row in range(1, 7):
        book[f"D{row}"] = f"=B{row}*2"
    book["F1:F3"] = ["Due now", "By label", "Later"]
    book["G1"] = "=SUBTOTAL(109,D1:D4)"
    book["G2"] = '=SUMIF(C1:C6,"Now",D1:D6)'
    book["G3"] = "=SUM(D5:D6)"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:G6").ColumnWidth = 12
    sheet.get("Range", "A2").EntireRow.Hidden = True
    book.calculate(True)
    book.save("orders.xlsx")
