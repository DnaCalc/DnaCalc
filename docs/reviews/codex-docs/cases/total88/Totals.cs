using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var name in new[] {"tables","plain"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(name+".xlsx");
    Excel.Application app = book.Application();
    book.Calculate(true);
    Console.WriteLine($"{name} {book.Formula("South!C2")} {book["South!C5"]}");
    app.ActiveWorkbook.Worksheets.FillAcrossSheets(app.Range["North!C2:C3"], Excel.XlFillWith.xlFillWithContents);
    book.Calculate(true);
    Console.WriteLine($"{book.Formula("South!C2")} {book["South!C5"]} {book["West!C5"]}");
    book.Save("cs-"+name+".xlsx");
}
