from dnacalc import Engine, ExcelError


def create(engine, kind=51, labels=False):
    book = engine.new_workbook()
    sheet = book.application.ActiveSheet
    book["A1:C4"] = [
        ["Branch", "Target", "Sales"],
        ["North", 1000, 200],
        ["East", 1200, 300],
        ["West", 900, 400],
    ]
    book["A5"] = "Total"
    book["B5"] = "=SUM(B2:B4)"
    book["C5"] = "=SUM(C2:C4)"
    sheet.get("Range", "A1:C5").ColumnWidth = 15
    book.calculate(True)
    chart = sheet.call("ChartObjects").call("Add", 4, 104, 410, 219).Chart
    chart.call("SetSourceData", sheet.get("Range", "A1:C4"), 2)
    chart.ChartType = kind
    chart.HasLegend = True
    chart.HasTitle = True
    chart.ChartTitle.Text = "Sales against target"
    if labels:
        for n in (1, 2):
            chart.call("SeriesCollection", n).HasDataLabels = True
    return book


def series(book, n=2):
    chart = book.application.ActiveSheet.call("ChartObjects", 1).Chart
    return chart.call("SeriesCollection", n)


def inspect(book):
    s = series(book)
    print(s.Name, s.AxisGroup, s.ChartType, book["C5"])


if __name__ == "__main__":
    with Engine() as engine:
        create(engine).save("sales.xlsx")

    for mode in ("keep", "axis", "line", "invalid", "fresh"):
        path = "py-" + mode + ".xlsx"
        with Engine() as engine:
            book = create(engine) if mode == "fresh" else engine.open_workbook("sales.xlsx")
            book["C4"] = 420
            print(mode, "before")
            inspect(book)
            sales = series(book)
            try:
                if mode in ("axis", "fresh"):
                    sales.AxisGroup = 2
                elif mode == "line":
                    sales.ChartType = 4
                elif mode == "invalid":
                    sales.AxisGroup = 3
            except ExcelError as why:
                print("refused", why)
            inspect(book)
            book.calculate(True)
            book.save(path)
        with Engine() as engine:
            book = engine.open_workbook(path)
            book.calculate(True)
            print("reopened")
            inspect(book)
