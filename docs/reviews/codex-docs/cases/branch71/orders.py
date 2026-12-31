"""Compare charges found from one price with the amounts actually changed."""
from dnacalc import Engine

def create(book, layout):
    app = book.application
    app.ActiveSheet.Name = "Rates"
    book["Rates!A1:D3"] = [
        ["Milk", "Unit", "North", "South"],
        ["Price", 150, None, None],
        ["Count", None, 2, 4],
    ]
    book["Rates!A4"] = "Total"
    book["Rates!C2"] = "=B2*C3"
    book["Rates!D4"] = "=SUM(C2:D2)"
    app.get("Range", "Rates!A1:D4").ColumnWidth = 12
    app.ActiveWorkbook.Worksheets.call("Add").Name = "Orders"
    book["Orders!A1:C1"] = [["South", "Count", "Charge"]]
    book["Orders!A2"] = "=Rates!B2"
    book["Orders!B2"] = "=Rates!D3"
    book["Orders!C2"] = "=A2*B2"
    book["Rates!D2"] = "=Orders!C2" if layout == "linked" else "=B2*D3"
    book.calculate(True)
    book.save(layout + ".xlsx")

def check(book, layout):
    app = book.application
    app.ActiveWorkbook.Worksheets.get("Item", "Rates").call("Activate")
    def cell(address):
        return app.get("Range", address)
    book.calculate(True)
    print(layout, app.ActiveSheet.Name, book["Rates!C2:D2"], book["Rates!D4"])
    book["Rates!B2"] = 250
    book.calculate(True)
    print(book["Rates!C2:D2"], book["Rates!D4"])
    print("Direct", cell("B2").DirectDependents.Address)
    print("All", cell("B2").Dependents.Address)
    print("Total uses", cell("D4").Precedents.Address)
    for address in ("Orders!A2", "Orders!C2", "Rates!D2", "Rates!D4"):
        print(address, [(s.text, s.value) for s in book.steps(address)])
    book.save(layout + "-revised.xlsx")

for layout in ("linked", "local"):
    with Engine() as engine:
        create(engine.new_workbook(), layout)
    with Engine() as engine:
        check(engine.open_workbook(layout + ".xlsx"), layout)
