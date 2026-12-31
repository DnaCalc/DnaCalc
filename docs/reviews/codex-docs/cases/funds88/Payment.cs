using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string name in new[] {"pending","reverse","low","high","blank","error"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook((name == "reverse" ? "pending" : name) + ".xlsx");
    Excel.Application app = book.Application();
    var src = new string[] {"Funds!R1C1:R3C2","Funds!R5C1:R7C2"};
    if (name == "reverse") Array.Reverse(src);
    book.Calculate(true);
    try {
        app.Range["Payment!A1"].Consolidate(src, Excel.XlConsolidationFunction.xlSum, true, true, false);
    } catch (Exception ex) when (name == "reverse") {
        Console.WriteLine(ex.Message);
        continue;
    }
    book.Calculate(true);
    Console.WriteLine($"{name} {book["Payment!B7"]} {book["Payment!B9"]}");
    book.Save("cs-" + name + ".xlsx");
}
