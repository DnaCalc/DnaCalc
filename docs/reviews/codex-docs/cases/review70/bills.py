"""Build three price lists and revise only the bills returned by Dependents."""
from dnacalc import Engine

def make(book, mode):
    book["A1:D4"] = [
        ["Item", "Price", "Product", "Count"],
        ["Milk", 150, "Tea", 4],
        ["Bread", 200, "Milk", 3],
        ["Tea", 65, "Milk", 1],
    ]
    book["E1:F1"] = [["Unit", "Charge"]]
    if mode != "separate":
        book["E2"] = "=XLOOKUP(C2:C4,A2:A4,B2:B4)"
    for i in range(2, 5):
        if mode == "separate":
            book[f"E{i}"] = f"=XLOOKUP(C{i},A2:A4,B2:B4)"
        unit = f"INDEX(E2#,{i-1})" if mode == "index" else f"E{i}"
        book[f"F{i}"] = f"=D{i}*{unit}"
    book["E6:E7"] = ["North", "South"]
    book["F6"] = "=F2"
    book["F7"] = "=SUM(F3:F4)"
    book["A6:B7"] = [["North bill", book["F6"]], ["South bill", book["F7"]]]
    book.application.get("Range", "A1:F7").ColumnWidth = 13
    book.save(mode + ".xlsx")

def revise(book, mode):
    book.calculate(True)
    app = book.application
    def cell(address):
        return app.get("Range", address)
    price = cell("B2")
    print(mode, "before", price.Dependents.Address, book["F6:F7"])
    book["B2"] = 250
    book.calculate(True)
    affected = price.Dependents
    print("after", affected.Address, "sources for South", cell("F7").Precedents.Address)
    for i in (6, 7):
        if app.call("Intersect", affected, cell(f"F{i}")) is not None:
            book[f"B{i}"] = book[f"F{i}"]
    print("bills", book["B6:B7"], "totals", book["F6:F7"])
    book.save(mode + "-py.xlsx")

for mode in ("spill", "separate", "index"):
    with Engine() as engine:
        make(engine.new_workbook(), mode)
    with Engine() as engine:
        revise(engine.open_workbook(mode + ".xlsx"), mode)
