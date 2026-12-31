from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:E1"] = [["Price", "Units", "Value", "Fee", "Total"]]
    for row in range(2, 6):
        book[f"B{row}"] = 2
        book[f"D{row}"] = f"=B{row}*5"
        if row != 3:
            book[f"C{row}"] = f"=A{row}*B{row}"
    book["A2"] = '=INDEX(STOCKHISTORY("MSFT",46000),2,2)'
    book["A4"] = "=NA()"
    book["A5"] = 150
    book["A7:D7"] = [[250, 3, 750, 15]]
    book["E7"] = "=SUM(C7:D7)"
    book.application.get("Range", "A1:E7").ColumnWidth = 12
    book.calculate(True)
    print("Source", book["A2:D5"])
    book.save("prices.xlsx")
