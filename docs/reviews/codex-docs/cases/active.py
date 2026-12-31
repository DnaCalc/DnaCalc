import dnacalc

for filename, address in [("play.xlsx", "B2"), ("selected.xlsx", "B3")]:
    for explicit in [False, True]:
        output = ("control-" if explicit else "active-") + filename
        with dnacalc.Engine() as e:
            book = e.open_workbook(filename)
            app = book.application
            if explicit:
                app.get("Range", address).call("Select")
            print(filename, "active", app.ActiveCell.Address, "selection", app.Selection.Address)
            app.ActiveCell.Value2 = "Hello from C"
            book.save(output)
        with dnacalc.Engine() as e:
            book = e.open_workbook(output)
            print(output, book["A1"], book[address])
