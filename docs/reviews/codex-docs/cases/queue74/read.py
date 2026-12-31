from dnacalc import Engine
for filename in ["queue", "removed", "fewer", "remaining", "py-Delete", "py-Hide", "py-Insert", "undo", "redo"]:
    with Engine() as engine:
        book = engine.open_workbook(filename + ".xlsx")
        book.calculate(True)
        chart = book.application.ActiveSheet.call("ChartObjects", 1).Chart
        series = chart.call("SeriesCollection", 1)
        print(filename, series.XValues, series.Values)
        for i in range(1, series.call("Points").Count + 1):
            label = series.call("Points", i).DataLabel
            print(i, label.Formula, label.Text)
