import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:B1"] = [["Price", "Fee"]]
    book["B2"] = 10
    for formula in ["=1/0", '=STOCKHISTORY("MSFT", 46000)', "=150"]:
        book["A2"] = formula
        book["A3:B3"] = [[90, 5]]
        row = book["A2:B2"]
        price = row[0][0]
        print(formula, price, price is dnacalc.Unsupported, isinstance(price, dnacalc.CellError))
        if price is dnacalc.Unsupported:
            print("Reason available", isinstance(book.why("A2"), str))
        try:
            book["A3:B3"] = row
        except dnacalc.ExcelError as error:
            print("ExcelError", error)
        except TypeError as error:
            print("TypeError", error)
        print("Destination", book["A3"], book["B3"])
