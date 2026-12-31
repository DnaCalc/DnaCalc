from dnacalc import Engine

for method in ("kept", "again", "before", "sort"):
    with Engine() as engine:
        book = engine.open_workbook("dispatch.xlsx")
        app = book.application
        tea = app.get("Range", "A3").Comment
        print(method, tea.Parent.Address, tea.call("Text"))
        if method == "before":
            tea.call("Text", "PAID - send")
        app.get("Range", "A2:C4").call("Sort", app.get("Range", "B2"), 2)
        if method == "again":
            assert book["A2"] == "Tea"
            tea = app.get("Range", "A2").Comment
        if method in ("kept", "again"):
            print("after sort", tea.Parent.Address, tea.call("Text"))
            tea.call("Text", "PAID - send")
        book.calculate(True)
        book.save("py-" + method + ".xlsx")
