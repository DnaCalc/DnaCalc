using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string name in new[] {"text", "quoted", "general"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(name + ".xlsx");
    book.Calculate(true);
    Excel.Application app = book.Application();
    Console.WriteLine($"{name} {book["B3"]} {book["B4"]} {book["B5"]}");
    Console.WriteLine(app.Range["B3:B4"].Replace("125", "150", Excel.XlLookAt.xlPart,
                                                  Excel.XlSearchOrder.xlByRows, false));
    book.Calculate(true);
    Console.WriteLine($"{book["B3"]} {book["B4"]} {book["B5"]} {app.Range["B3"].NumberFormat}");
    book.Save($"cs-replace-{name}.xlsx");
}
