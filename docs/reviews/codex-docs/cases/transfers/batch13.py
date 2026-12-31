import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:D1"] = [["Incoming","One at a time","Both","Wrapped"]]
    book["A2:A3"] = ["=5*100",75]
    for row in (2,3):
        data = book[f"A{row}:A{row}"]
        print(row,repr(data))
        book[f"B{row}:B{row}"] = data
        book[f"D{row}:D{row}"] = [[data]]
    book["C2:C3"] = book["A2:A3"]
    for column in "ABCD":
        book[column+"4"] = f"=SUM({column}2:{column}3)"
    print(book["A2:D4"])
    book.save("py-batches.xlsx")

with dnacalc.Engine() as engine:
    again = engine.open_workbook("py-batches.xlsx")
    again.calculate(True)
    print(again["A2:D4"],again.formula("B2"))
