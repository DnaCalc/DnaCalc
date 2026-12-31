using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;
using System.Runtime.InteropServices;

foreach (var mode in new[] { "keep", "axis", "line", "invalid" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("sales.xlsx");
    book["C4"] = 420;
    dynamic sheet = book.Application().ActiveSheet;
    dynamic sales = sheet.ChartObjects(1).Chart.SeriesCollection(2);
    try {
        if (mode == "axis") sales.AxisGroup = Excel.XlAxisGroup.xlSecondary;
        if (mode == "line") sales.ChartType = Excel.XlChartType.xlLine;
        if (mode == "invalid") sales.AxisGroup = (Excel.XlAxisGroup)3;
    }
    catch (COMException why) { Console.WriteLine($"refused {why.Message}"); }
    Console.WriteLine($"{mode} {sales.Name} {(int)sales.AxisGroup} {(int)sales.ChartType} {book["C5"]}");
    book.Calculate(true);
    book.Save("cs-" + mode + ".xlsx");
}
