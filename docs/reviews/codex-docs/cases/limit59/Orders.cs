using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string shape in new[] { "grow", "ready", "range" }) {
    foreach (string kind in new[] { "custom", "whole" }) {
        using var engine = new DnaCalcEngine();
        var file = shape + "-" + kind + ".xlsx";
        var book = engine.OpenWorkbook(file);
        try {
            book.Enter("A5", "6");
        } catch (DnaCalcException e) {
            Console.WriteLine(e.Message);
        }
        Excel.Application app = book.Application();
        var rule = app.Range["A5"].Validation;
        Console.WriteLine($"{file} {rule.Value} {book["E9"]} {book["E10"]}");
        book.Save("cs-" + file);
    }
}
