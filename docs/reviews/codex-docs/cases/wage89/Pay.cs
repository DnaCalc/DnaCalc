using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var (label,address) in new[] {("block","B2:B4"), ("finish","B3"),
                                       ("times","B2:B3"), ("calc","B4")}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("shift.xlsx");
    Excel.Application app = book.Application();
    var target = app.Range[address];
    if (label == "times") target.Value2 = target.Value2;
    else target.Formula2 = target.Formula2;
    book.Calculate(true);
    Console.WriteLine($"{label} {book["B2"]} {book["B3"]} {book["B5"]} {book["B6"]} {book["B8"]}");
    book.Save("cs-"+label+".xlsx");
}
