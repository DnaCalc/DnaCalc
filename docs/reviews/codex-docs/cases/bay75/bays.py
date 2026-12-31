from dnacalc import Engine

def chart_for(sheet):
    chart = sheet.call("ChartObjects").call("Add", 6, 98, 354, 198).Chart
    chart.call("SetSourceData", sheet.get("Range", "A1:B4"), 2)
    chart.ChartType = 51
    chart.HasTitle = True
    chart.ChartTitle.Text = "Pallets per bay"
    chart.HasLegend = True
    return chart

def inspect(chart):
    count = chart.call("SeriesCollection").Count
    series = chart.call("SeriesCollection", count)
    assert series.Name == "Pallets"
    print(count, series.Formula, series.XValues, series.Values)
    return series.XValues[0], series.Values[0]

def build(mode):
    with Engine() as engine:
        book = engine.new_workbook()
        sheet = book.application.ActiveSheet
        sheet.get("Range", "A1:B4").ColumnWidth = 15
        sheet.get("Range", "A1:B1").Font.Bold = True
        sheet.get("Range", "A2:A4").NumberFormat = "@"
        book["A1:B4"] = [["Bay", "Pallets"], ["3", 8], ["2", 12], ["1", 30]]
        sheet.get("Range", "A2:A4").NumberFormat = "General"
        book["C1"] = "Bay 1"
        book["C2"] = '=SUMIF(A2:A4,"1",B2:B4)'
        book.calculate(True)
        if mode == "before":
            chart = chart_for(sheet)
        if mode != "literal":
            book["A3"] = '="2"'
        book.calculate(True)
        assert book["A2:A4"] == [["3"], ["2"], ["1"]]
        assert book["C2"] == 30
        if mode != "before":
            chart = chart_for(sheet)
        if mode == "explicit":
            chart.call("SeriesCollection", 1).call("Delete")
            chart.call("SeriesCollection", 1).XValues = sheet.get("Range", "A2:A4")
        print(mode, "before save")
        inspect(chart)
        book.save(mode + ".xlsx")

def export(mode):
    with Engine() as engine:
        source = engine.open_workbook(mode + ".xlsx")
        source.calculate(True)
        print(mode, "reopened", source["A2:B4"], source["C2"])
        chart = source.application.ActiveSheet.call("ChartObjects", 1).Chart
        labels, values = inspect(chart)
        report = engine.new_workbook()
        report["A1:B1"] = [["Bay", "Pallets"]]
        report["A2:B4"] = [[int(x), y] for x, y in zip(labels, values)]
        report["C1"] = "Bay 1"
        report["C2"] = "=SUMIF(A2:A4,1,B2:B4)"
        report.calculate(True)
        print("Bay 1", report["C2"])
        report.save("list-" + mode + ".xlsx")

if __name__ == "__main__":
    for mode in ("literal", "before", "after", "explicit"):
        build(mode)
        export(mode)
