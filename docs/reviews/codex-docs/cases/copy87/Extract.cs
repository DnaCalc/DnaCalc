using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string name in new[] {"above","beside","twice","headers","empty"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("orders.xlsx");
    Excel.Application app = book.Application();
    void Take(string test, string target) {
        book.Calculate(true);
        app.Range["A9:C13"].AdvancedFilter(Excel.XlFilterAction.xlFilterCopy, app.Range[test], app.Range[target], false);
        book.Calculate(true);
        Console.WriteLine($"{name} {book["E10"]} {book["E11"]} {book["E12"]} {book["E13"]}");
    }
    if (name == "twice" || name == "headers") Take("D1:D2","F1");
    if (name == "empty") book["D5"] = "South";
    Take("D4:D5", name switch {"above" or "empty" => "A1", "headers" => "F1:H1", _ => "F1"});
    book.Save("cs-" + name + ".xlsx");
}
