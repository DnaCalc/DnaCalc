from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B3"] = [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]
    book["A4"] = "Payment"
    book["B4"] = "=PMT(B3/12, B2, -B1)"
    print(round(book["B4"], 2), book.formula("B4"))
    book["B3"] = 0.115
    print(round(book["B4"], 2))

    book["A3"] = "Test up to"
    book["A4"] = "At that rate"
    book["A5:B6"] = [["Monthly limit",2650],["Step",0.0025]]
    book["A8:B8"] = [["Rate","Monthly"]]
    book["A9"] = 0.0925
    for i in range(9,19):
        book[f"B{i}"] = f'=IF(ISNUMBER(A{i}),PMT(A{i}/12,$B$2,-$B$1),"")'
    book["A20:A22"] = ["Rates tried","Highest","Within limit?"]
    book["B20"] = "=COUNT(A9:A18)"
    book["B21"] = "=MAX(B9:B18)"
    book["B22"] = '=IF(B21<=B5,"YES","NO")'
    cells = lambda a: book.application.get("Range", a)
    cells("A1:B1").ColumnWidth = 20
    for area in ["B3","B6","A9:A18"]:
        cells(area).NumberFormat = "0.00%"
    for area in ["B1","B4:B5","B9:B18","B21"]:
        cells(area).NumberFormat = "#,##0.00"
    for area in ["A8:B8","A22:B22"]:
        cells(area).Font.Bold = True
    book.calculate(True)
    book.save("loan.xlsx")
