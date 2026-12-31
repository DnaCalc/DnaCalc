using DnaCalc;

foreach (string tag in new[] {"original", "missing", "single", "error", "blank", "zero"})
{
    using var engine = new DnaCalcEngine();
    var source = engine.OpenWorkbook(tag + ".xlsm");
    source.Calculate(true);
    dynamic sheet = source.Application().ActiveSheet;
    dynamic chart = sheet.ChartObjects("Region chart").Chart;
    dynamic series = chart.SeriesCollection(1);
    object[,] row = series.Values;
    object first = row.GetValue(row.GetLowerBound(0), row.GetLowerBound(1))!;
    Console.WriteLine($"{tag} {source["B5"]} {source["F5"]} {first ?? "null"}");
    var report = engine.NewWorkbook();
    report["A1:F1"] = new object[,] {{"Region", "Q1", "Q2", "Q3", "Q4", "Year"}};
    report["A2"] = series.Name;
    report["B2:E2"] = row;
    report["F2"] = "=SUM(B2:E2)";
    report.Calculate(true);
    Console.WriteLine($"report {report["F2"]}");
    report.Save("cs-" + tag + ".xlsx");
}
