"""Two monthly statements and one receipt. Use the released Python wheel."""
from dnacalc import Engine, ExcelError

for month, amount in [("Jan", 1200), ("Feb", 750)]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:B2"] = [[month, amount], ["Paid", 150]]
        book["A3"] = "Due"
        book["B3"] = "=B1-B2"
        book.calculate(True)
        book.save(month + ".xlsx")

for route in ["close", "keep", "direct", "retry"]:
    with Engine() as engine:
        jan = engine.open_workbook("Jan.xlsx")
        feb = engine.open_workbook("Feb.xlsx")
        app = jan.application
        target = app.Workbooks.get("Item", "Feb.xlsx")
        sheet = target.get("Worksheets", 1)
        paid = sheet.get("Range", "B2")
        assert target.Name == "Feb.xlsx"
        assert sheet.get("Range", "A1").Value2 == "Feb" and paid.Value2 == 150
        if route == "direct":
            paid = feb.application.get("Range", "B2")
        if route != "keep":
            jan.close()
        try:
            paid.Value2 = 350
            print(route, "updated")
        except ExcelError as error:
            print(route, str(error))
            if route == "retry":
                feb.application.get("Range", "B2").Value2 = 350
        print("February open", feb["A1:B3"])
        feb.save("py-" + route + ".xlsx")
