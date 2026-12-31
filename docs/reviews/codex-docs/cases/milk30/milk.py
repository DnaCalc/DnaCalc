from dnacalc import Engine, ExcelError

def explain(book):
    book.calculate(True)
    print("Other price", book["B3"], book.why("B3"))
    for addr in ("C1", "C2", "C3", "C4"):
        print(addr, book[addr], book.why(addr))
        try:
            steps = book.steps(addr)
            print("Steps", len(steps), steps[-1].value)
        except ExcelError as error:
            print("Steps refused", error)

for name, price in [("number", 20), ("error", "=1/0"),
                    ("pending", '=STOCKHISTORY("MSFT", 46000)')]:
    filename = "py-" + name + ".xlsx"
    print(filename)
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:B3"] = [["bread", 18.5], ["milk", 21.99], ["other", None]]
        book["B3"] = price
        book["C1"] = '=XLOOKUP("milk",A1:A3,B1:B3)'
        book["C2"] = '=ROUND(6*XLOOKUP("milk",A1:A3,B1:B3),2)'
        book["C3"] = '=ROUND(6*XLOOKUP("milk",A1:A2,B1:B2),2)'
        book["C4"] = '=ROUND(6*C1,2)'
        explain(book)
        book.save(filename)
    with Engine() as check:
        explain(check.open_workbook(filename))
