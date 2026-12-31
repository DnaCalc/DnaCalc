using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;
foreach (var (name,stop) in new[] {("stop",0.115),("length",0.0),("below",0.1149),("above",0.1151)}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("loan.xlsx");
    Excel.Application app = book.Application();
    var target = app.Range["A9:A18"];
    if (name == "length")
        target.DataSeries(Excel.XlRowCol.xlColumns,Excel.XlDataSeriesType.xlDataSeriesLinear,
                          Excel.XlDataSeriesDate.xlDay,0.0025);
    else
        target.DataSeries(Excel.XlRowCol.xlColumns,Excel.XlDataSeriesType.xlDataSeriesLinear,
                          Excel.XlDataSeriesDate.xlDay,0.0025,stop);
    book.Calculate(true);
    Console.WriteLine($"{name} {book["A18"]} {book["B20"]} {book["B21"]} {book["B22"]}");
    book.Save("cs-"+name+".xlsx");
}
