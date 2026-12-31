"""Mark assembly cancelled and read the amount a collection script would send."""
from dnacalc import Engine
for name in ("visible", "flag"):
    for step in ("application", "book", "full", "application-full"):
        with Engine() as engine:
            book = engine.open_workbook(name+".xlsx")
            book.calculate(True)
            app = book.application
            sheet = app.ActiveSheet
            if name == "flag":
                book["B6"] = False
            assert book["C4"] == 225
            if name == "flag":
                book["B6"] = True
            else:
                sheet.get("Range","B3").Font.Strikethrough = True
            if step == "application":
                app.call("Calculate")
            elif step == "application-full":
                app.call("CalculateFull")
            else:
                book.calculate(step == "full")
            amount = book["C4"]
            print(name, step, amount)
            book["A7:B7"] = [["To collect", amount]]
            book.save(f"py-{name}-{step}.xlsx")
