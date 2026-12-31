from dnacalc import Engine, Missing

for mode in ("linked","original"):
    with Engine() as engine:
        book = engine.open_workbook("South.xlsm")
        sheet = book.application.ActiveSheet
        header = book.application.ActiveWorkbook.Worksheets.call("Add",Missing,sheet)
        header.Name = "Calendar"
        book["Calendar!B3:E3"] = book["Sales!B3:E3"]
        chart = sheet.call("ChartObjects", "Region chart").Chart
        series = chart.call("SeriesCollection", 1)
        if mode == "linked":
            series.XValues = header.get("Range","B3:E3")
        series.HasDataLabels = True
        series.call("DataLabels").ShowCategoryName = True
        series.call("DataLabels").ShowValue = True
        print(mode,series.XValues,series.Values)
        sheet.get("Range","B3").EntireColumn.Hidden = True
        book.calculate(True)
        print(mode,series.XValues,series.Values)
        book.save(mode + ".xlsm")
    with Engine() as engine:
        again = engine.open_workbook(mode + ".xlsm")
        again.calculate(True)
        sales = again.application.ActiveWorkbook.Worksheets.get("Item","Sales")
        series = sales.call("ChartObjects","Region chart").Chart.call("SeriesCollection",1)
        print(mode,series.XValues,series.Values)
        print([series.call("Points",i).DataLabel.Text for i in (1,2,3)])
