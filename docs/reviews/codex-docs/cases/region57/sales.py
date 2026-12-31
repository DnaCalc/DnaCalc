from dnacalc import Engine, ExcelError

for tag, first in [
    ("original", 9800),
    ("missing", '=STOCKHISTORY("MSFT",46000)'),
    ("single", '=100*INDEX(STOCKHISTORY("MSFT",46000,46000,0,0,1),1,1)'),
    ("error", "=NA()"),
    ("blank", None),
    ("zero", 0),
]:
    with Engine() as engine:
        source = engine.open_workbook("South.xlsm")
        source["B5"] = first
        source["F5"] = "=SUM(B5:E5)"
        source.calculate(True)
        print(tag, "source", source["B5:F5"])
        sheet = source.application.ActiveSheet
        try:
            print("Range", sheet.get("Range", "B5:E5").Value2)
        except ExcelError as reason:
            print("Range refused", reason)
        series = sheet.call("ChartObjects", "Region chart").Chart.call("SeriesCollection", 1)
        row = series.Values
        print(series.Name, series.Formula, row, engine.SUM(row))
        source.save(tag + ".xlsm")
        report = engine.new_workbook()
        report["A1:F1"] = [["Region", "Q1", "Q2", "Q3", "Q4", "Year"]]
        report["A2"] = series.Name
        report["B2:E2"] = row
        report["F2"] = "=SUM(B2:E2)"
        report.calculate(True)
        print("report", report["F2"])
        report.save("py-" + tag + ".xlsx")
