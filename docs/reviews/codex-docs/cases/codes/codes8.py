import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:B2"] = [["0012", 85], ["12", 260]]
    app = book.application
    values = app.get("Range", "A1:B2").Value2
    print("Read", values)
    app.get("Range", "D1:E2").Value2 = values
    book["G1:H2"] = values
    for code, price in [("A", "B"), ("D", "E"), ("G", "H")]:
        book[code + "3"] = f"=XLOOKUP({code}2,{code}1:{code}2,{price}1:{price}2)"
        print(code, book[code + "1:" + price + "3"])
    book.save("py-codes.xlsx")

with dnacalc.Engine() as check:
    book = check.open_workbook("py-codes.xlsx")
    book.calculate(True)
    print("Reopened", book["A1:H3"])
