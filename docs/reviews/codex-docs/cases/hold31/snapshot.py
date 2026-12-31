"""Make a price snapshot from three different kinds of failed calculation."""
from dnacalc import Engine

with Engine() as engine:
    for name, formula in [("missing", "=FILTER(D2:D3,D2:D3>300)"),
                          ("blocked", "=SORT(D2:D3)"),
                          ("division", "=1/0"), ("na", "=NA()"), ("sale", "=D2")]:
        book = engine.new_workbook()
        book["A1:D1"] = [["Item","Invoice","Current","Prices"]]
        book["A2:A5"] = ["Supplies","Transport","Due","Errors"]
        book["D2:D3"] = [150,200]
        book["C3"] = 25
        book["C2"] = formula
        book["B2:B3"] = book["C2:C3"]
        book["B4"] = '=IFERROR(SUM(B2:B3),"Hold")'
        book["B5"] = "=SUM(--ISERROR(B2:B3))"
        book.application.get("Range","A1:D5").ColumnWidth = 16
        book.calculate(True)
        print(name, book["B2:B5"])
        book.save(name + ".xlsx")
        book.close()
