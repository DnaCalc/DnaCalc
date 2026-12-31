using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var name in new[] {"pending", "blank", "error", "known"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(name + ".xlsx");
    book.Calculate(true);
    Excel.Application app = book.Application();
    Console.WriteLine($"{name} {book["Feed!A3"]} {book["Statement!B7"]}");
    var source = app.Range["Feed!A2:A4"];
    Console.WriteLine(source.TextToColumns(app.Range["Statement!A2"], Other: true, OtherChar: "|"));
    book.Calculate(true);
    Console.WriteLine($"{book["Statement!B3"]} {book["Statement!B7"]}");
    book.Save($"cs-update-{name}.xlsx");
}
