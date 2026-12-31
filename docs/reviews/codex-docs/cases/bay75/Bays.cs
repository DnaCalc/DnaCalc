using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string mode in new[]{"before", "after"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("literal.xlsx");
    dynamic sheet = book.Application().ActiveSheet;
    sheet.ChartObjects(1).Delete();
    if (mode == "after") book["A3"] = "=\"2\"";
    book.Calculate(true);
    dynamic chart = sheet.ChartObjects().Add(6,98,354,198).Chart;
    chart.SetSourceData(sheet.Range["A1:B4"],Excel.XlRowCol.xlColumns);
    chart.ChartType = Excel.XlChartType.xlColumnClustered;
    chart.HasTitle = true;
    chart.ChartTitle.Text = "Pallets per bay";
    chart.HasLegend = true;
    if (mode == "before") book["A3"] = "=\"2\"";
    book.Calculate(true);
    int count = chart.SeriesCollection().Count;
    dynamic series = chart.SeriesCollection(count);
    object[,] x = series.XValues, y = series.Values;
    Console.WriteLine($"{mode} {count} {series.Name} {string.Join(",",x.Cast<object>())} {string.Join(",",y.Cast<object>())} {book["C2"]}");
    book.Save("cs-" + mode + ".xlsx");
}
