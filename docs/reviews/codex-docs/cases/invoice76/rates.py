from dnacalc import Engine

for label, visibility, source in (
    ("old", 0, "Paid"),
    ("new", 0, "Rates"),
    ("shown", -1, "Paid"),
    ("deep", 2, "Paid"),
):
    with Engine() as engine:
        book = engine.new_workbook()
        app = book.application
        paid = app.ActiveSheet
        paid.Name = "Paid"
        rates = app.ActiveWorkbook.Worksheets.call("Add")
        rates.Name = "Rates"
        invoice = app.ActiveWorkbook.Worksheets.call("Add")
        invoice.Name = "Invoice"
        for sheet in (invoice, rates, paid):
            sheet.get("Range", "A1:B4").ColumnWidth = 15
            sheet.get("Range", "A1:B1").Font.Bold = True
            sheet.get("Range", "A1:B4").Value2 = [
                ["Item", "Milk"], ["Units", 4], ["Unit price", 100], ["Charge", None]
            ]
            sheet.get("Range", "B4").Formula = "=B2*B3"
        invoice.get("Range", "B3").Formula = "=Rates!B3"
        app.ActiveWorkbook.Names.call("Add", "UnitPrice", f"={source}!$B$3")
        invoice.call("Activate")
        paid.Visible = visibility
        rates.Visible = visibility
        book.calculate(True)
        assert book["Invoice!B4"] == book["Rates!B4"] == book["Paid!B4"] == 400
        book.save(label + ".xlsx")
