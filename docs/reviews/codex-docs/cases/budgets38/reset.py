"""Clear only manually entered budgets for the branch showing in the filter."""
from dnacalc import Engine

for branch in ("North","South"):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C4"] = [["Branch","Budget","Revised"],["North",150,100],
                         ["South",200,180],["North",None,60]]
        book["B4"] = "=5*13"
        book["A5"] = "Visible"
        book["A6"] = "All"
        for col in ("B","C"):
            book[col+"5"] = f"=SUBTOTAL(109,{col}2:{col}4)"
            book[col+"6"] = f"=SUM({col}2:{col}4)"
        app = book.application
        app.get("Range","A1:C6").ColumnWidth = 14
        app.get("Range","A1:C4").call("AutoFilter",1,branch)
        book.calculate(True)
        book.save(branch+".xlsx")

    for safe in (False,True):
        with Engine() as engine:
            book = engine.open_workbook(branch+".xlsx")
            app = book.application
            requested = app.get("Range","B2:B4")
            visible = requested.call("SpecialCells",12)
            constants = visible.call("SpecialCells",2)
            target = constants
            if safe:
                target = app.call("Intersect",visible,constants)
            print(branch,safe,visible.Address,constants.Address,target.Address)
            target.call("ClearContents")
            book.calculate(True)
            print(book["A1:C6"])
            book.save(("guarded-" if safe else "python-")+branch+".xlsx")
