using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;
foreach (var input in new[] {"due","time"}) {
    foreach (var (method,kind) in new[] {("days",5),("auto",0),("series",2),("linear",-1)}) {
        using var engine = new DnaCalcEngine();
        var book = engine.OpenWorkbook(input+".xlsx");
        Excel.Application app = book.Application();
        var target = app.Range["A2:A5"];
        if (kind < 0)
            target.DataSeries(Excel.XlRowCol.xlColumns,Excel.XlDataSeriesType.xlChronological,
                              Excel.XlDataSeriesDate.xlDay,1);
        else
            app.Range["A2"].AutoFill(target,(Excel.XlAutoFillType)kind);
        book.Calculate(true);
        Console.WriteLine($"{input} {method} {book["A2"]} {book["A3"]} {book["C7"]}");
        book.Save($"cs-{input}-{method}.xlsx");
    }
}
