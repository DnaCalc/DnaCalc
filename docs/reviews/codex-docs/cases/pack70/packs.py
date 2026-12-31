from dnacalc import Engine

def register(engine):
    @engine.function
    def PACK_FOR(units: int):
        if units % 1 or units < 1 or units > 6:
            return "Hold"
        return units * 75

    @engine.function
    def CHECK_FOR(units: float):
        return PACK_FOR(units)

    @engine.function
    def UNITS_SEEN(units: int):
        return units

    return PACK_FOR

with Engine() as engine:
    price = register(engine)
    book = engine.new_workbook()
    book["A1:F1"] = [["Cases", "Received", "Typed", "Checked", "Sheet", "Python"]]
    book["A2:A5"] = [2, 1.5, 2.5, 6.5]
    for i in range(2, 6):
        book[f"B{i}"] = f"=UNITS_SEEN(A{i})"
        book[f"C{i}"] = f"=PACK_FOR(A{i})"
        book[f"D{i}"] = f"=CHECK_FOR(A{i})"
        book[f"E{i}"] = f'=IF(AND(A{i}=INT(A{i}),A{i}>=1,A{i}<=6),75*A{i},"Hold")'
        book[f"F{i}"] = price(book[f"A{i}"])
    book["A6"] = "Invoice"
    for col in "CDEF":
        book[col+"6"] = f'=IF(COUNT({col}2:{col}5)=4,SUM({col}2:{col}5),"Hold")'
    print(book["A1:F6"])
    book.save("orders.xlsx")

with Engine() as engine:
    register(engine)
    book = engine.open_workbook("orders.xlsx")
    book.calculate(True)
    print(book["A1:F6"])
    book.save("python.xlsx")
    for units in [1, 2, 3, 4, 5, 6, 7, 1.49, 1.5, 1.51, 2.49, 2.5, 2.51, 6.49, 6.5, 6.51]:
        book["A2"] = units
        print(book["A2:E2"][0])
