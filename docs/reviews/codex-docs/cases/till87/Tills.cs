using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string name in new[] {"New","Fixed","Different","Plain"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(name + ".xlsx");
    Excel.Application app = book.Application();
    book.Calculate(true);
    app.Range["A1:D5"].Subtotal(1, Excel.XlConsolidationFunction.xlSum, new int[]{2,3}, true, false);
    book.Calculate(true);
    Console.WriteLine($"{name} {book["A4"]} {book["A6"]}");
    book.Save("cs-" + name + ".xlsx");
}
