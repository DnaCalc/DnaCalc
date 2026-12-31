using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string name in new[] { "stop", "warning", "information" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(name + ".xlsx");
    try {
        book.Enter("B2", "10");
    } catch (DnaCalcException e) {
        Console.WriteLine(e.Message);
    }
    Excel.Application app = book.Application();
    var rule = app.Range["B2"].Validation;
    Console.WriteLine($"{name} {rule.ShowError} {rule.Value} {book["D5"]}");
    book.Save("cs-" + name + ".xlsx");
}
