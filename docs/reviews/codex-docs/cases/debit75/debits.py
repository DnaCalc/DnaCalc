from dnacalc import Engine, Missing

def build(filename, local):
    with Engine() as engine:
        book = engine.new_workbook()
        app = book.application
        s = app.ActiveSheet
        s.Name = "Charges"
        directory = app.ActiveWorkbook.Worksheets.call("Add", Missing, s)
        directory.Name = "Branches"
        book["Branches!A1:A4"] = ["Branch", "North", "East", "West"]
        book["Charges!A1:C4"] = [["Branch", "Amount", "Status"],
                                 ["North", 120, "Paid"], ["East", 430, "Due"], ["West", 750, "Due"]]
        for row in range(2, 5):
            book[f"Charges!A{row}"] = f"=Branches!A{row}"
        book["Charges!A6"] = "Shown"
        book["Charges!B6"] = "=SUBTOTAL(109,B2:B4)"
        s.get("Range", "A1:C6").ColumnWidth = 18
        s.get("Range", "A1:C1").Font.Bold = True
        s.get("Range", "A6:B6").Font.Bold = True
        s.call("Activate")
        book.calculate(True)
        chart = s.call("ChartObjects").call("Add", 6, 138, 380, 205).Chart
        chart.call("SetSourceData", s.get("Range", "B1:B4"), 2)
        chart.ChartType = 51
        chart.HasLegend = False
        chart.HasTitle = True
        chart.ChartTitle.Text = "Charges by branch"
        series = chart.call("SeriesCollection", 1)
        series.XValues = (s if local else directory).get("Range", "A2:A4")
        series.HasDataLabels = True
        labels = series.call("DataLabels")
        labels.ShowCategoryName = True
        labels.ShowValue = True
        book.calculate(True)
        book.save(filename)

def read(book):
    sheet = book.application.ActiveWorkbook.Worksheets.get("Item","Charges")
    series = sheet.call("ChartObjects",1).Chart.call("SeriesCollection",1)
    count = series.call("Points").Count
    points = [series.call("Points",i).DataLabel.Text for i in range(1,count+1)]
    return series.Formula, series.XValues, series.Values, points, book["Charges!B6"]

if __name__ == "__main__":
    for mode in ("direct", "local"):
        file = mode + ".xlsx"
        build(file, mode == "local")
        for change in ("hide", "due", "all"):
            with Engine() as engine:
                book = engine.open_workbook(file)
                sheet = book.application.ActiveWorkbook.Worksheets.get("Item","Charges")
                if change == "hide":
                    sheet.get("Range","A2").EntireRow.Hidden = True
                if change == "due":
                    sheet.get("Range","A1:C4").call("AutoFilter",3,"Due")
                book.calculate(True)
                print(mode, change, "live", read(book))
                saved = mode + "-" + change + ".xlsx"
                book.save(saved)
            with Engine() as engine:
                book = engine.open_workbook(saved)
                book.calculate(True)
                print(mode, change, "reopened", read(book))
