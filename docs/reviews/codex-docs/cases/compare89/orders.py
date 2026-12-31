from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:D4"] = [["Item", "Units", "Price", "Order total"],
                     ["Milk", 2, 150, None], ["Tea", 0, 75, None], ["Bread", 0, 65, None]]
    cells = lambda address: book.application.get("Range",address)
    cells("A1:D1").ColumnWidth = 16
    cells("A1:D1").Font.Bold = True
    cells("D2").Font.Bold = True
    cells("C2:D4").NumberFormat = "#,##0.00"
    book["D2"] = "=SUM(B2:B4*C2:C4)"
    book.calculate(True)
    print(book.formula("D2"),book["D2"])
    book.save("old.xlsx")

for name,field in [("book","Formula"),("control","Formula2")]:
    with Engine() as engine:
        book = engine.open_workbook("old.xlsx")
        target = book.application.get("Range","D2")
        print(field,getattr(target,field))
        setattr(target,field,getattr(target,field))
        book.calculate(True)
        print(book.formula("D2"),book["D2"])
        book.save(name+".xlsx")
