using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;
foreach (var mode in new[] { "copy", "cell" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("base.xlsx");
    Excel.Application app = book.Application();
    var rule = app.Range["E2"].Validation;
    rule.Add(1, 1, 8, mode == "copy" ? book.Formula("E3") : "=E3");
    rule.ShowError = true;
    try {
        book.Enter("E2", "10");
    } catch (DnaCalcException error) {
        Console.WriteLine(error.Message);
    }
    Console.WriteLine($"{mode} {rule.Formula1} {rule.Value} {book["E2"]} {book["E3"]} {book["E4"]} {book["E7"]}");
    book.Save("cs-" + mode + ".xlsx");
}
