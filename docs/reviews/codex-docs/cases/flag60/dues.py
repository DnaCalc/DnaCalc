from dnacalc import Engine

def configure(engine):
    @engine.function
    def FLAG_TEXT(paid: str):
        return paid

    @engine.function
    def BALANCE_FOR(amount: float, paid: bool):
        return 0 if paid else amount

with Engine() as engine:
    configure(engine)
    book = engine.new_workbook()
    book["A1:H1"] = [["Charge", "Paid", "Export", "Imported", "Direct", "Sheet", "Checked", "As number"]]
    book["A2:B4"] = [[750, False], [250, True], [125, False]]
    for row in (2, 3, 4):
        book[f"C{row}"] = f"=FLAG_TEXT(B{row})"
        book[f"D{row}"] = f"=BALANCE_FOR(A{row},C{row})"
        book[f"E{row}"] = f"=BALANCE_FOR(A{row},B{row})"
        book[f"F{row}"] = f"=IF(C{row},0,A{row})"
        book[f"G{row}"] = f"=BALANCE_FOR(A{row},IF(C{row},TRUE,FALSE))"
        book[f"H{row}"] = f'=BALANCE_FOR(A{row},IF(B{row},"1","0"))'
    for col in "DEFGH":
        book[col+"5"] = f"=SUM({col}2:{col}4)"
    print(book["A1:H5"])
    print(engine.failure)
    book.save("export.xlsx")

with Engine() as engine:
    configure(engine)
    book = engine.open_workbook("export.xlsx")
    book.calculate(True)
    print(book["A1:H5"])
    book.save("py.xlsx")
