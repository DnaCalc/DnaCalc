using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string test in new[] { "shares", "prefix", "error", "fixed" }) {
    using var engine = new DnaCalcEngine();
    string name = test + ".xlsx";
    var book = engine.OpenWorkbook(name);
    book["C3"] = 200;
    book.Calculate(true);
    Excel.Application app = book.Application();
    foreach (string cell in new[] { "D2", "D3", "D4" }) {
        var format = app.Range[cell].DisplayFormat;
        Console.WriteLine($"{test} {cell} {book[cell]} {format.NumberFormat}");
    }
    book.Save("cs-" + name);
}
