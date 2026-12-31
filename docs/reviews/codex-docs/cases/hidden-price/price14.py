import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    app = book.application
    approved = app.ActiveSheet
    approved.Name = "Approved"
    book["Approved!A1:B2"] = [["Approved", None], ["Price", 150]]
    estimate = app.ActiveWorkbook.Worksheets.call("Add")
    estimate.Name = "Estimate"
    book["Estimate!A1:B2"] = [["Estimate", None], ["Price", 100]]
    approved.call("Activate")
    estimate.Visible = 0
    print("Before saving", app.ActiveSheet.Name, app.ActiveSheet.Visible)
    book.save("prices.xlsx")

for mode in ("active", "explicit"):
    with dnacalc.Engine() as engine:
        book = engine.open_workbook("prices.xlsx")
        app = book.application
        print("Reopened", app.ActiveSheet.Name, app.ActiveSheet.Visible)
        if mode == "explicit":
            app.ActiveWorkbook.Worksheets.get("Item", "Approved").call("Activate")
        app.ActiveSheet.get("Range", "B2").Value2 = 175
        print(mode, book["Estimate!B2"], book["Approved!B2"])
        book.save("py-" + mode + ".xlsx")

with dnacalc.Engine() as engine:
    app = engine.open_workbook("prices.xlsx").application
    try:
        app.ActiveWorkbook.Worksheets.get("Item", "Estimate").call("Activate")
    except dnacalc.ExcelError as why:
        print("Activate Estimate", why)
