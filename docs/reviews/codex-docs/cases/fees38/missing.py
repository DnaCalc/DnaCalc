"""Only genuinely empty fees need the standard charge. A waiver must stay a formula."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B6"] = [["Order","Fee"],["Red",None],["Blue",None],
                     ["Green",25],["Gold",None],["Total",None]]
    book["B3"] = '=""'
    book["B6"] = "=SUM(B2:B5)"
    book.application.get("Range","A1:B6").ColumnWidth = 14
    book.calculate(True)
    book.save("fees.xlsx")

with Engine() as engine:
    book = engine.open_workbook("fees.xlsx")
    fees = book.application.get("Range","B2:B5")
    for kind in [2,-4123,4]:
        print(kind,fees.call("SpecialCells",kind).Address)
    fees.call("SpecialCells",4).Value2 = 75
    book.calculate(True)
    print(book["A1:B6"],book.formula("B3"))
    book.save("filled.xlsx")
