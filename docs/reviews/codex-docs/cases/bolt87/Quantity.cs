using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var name in new[] {"record","scale","clean"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(name + ".xlsx");
    Excel.Application app = book.Application();
    book.Calculate(true);
    app.Range["A1:B4"].AdvancedFilter(Excel.XlFilterAction.xlFilterCopy, app.Range["D1:D2"], app.Range["G1"], false);
    book.Calculate(true);
    var qty = app.Range["H2"];
    Console.WriteLine($"{name} {book["H2"]} {qty.NumberFormat} {qty.Text}");
    book.Save("cs-" + name + ".xlsx");
}
