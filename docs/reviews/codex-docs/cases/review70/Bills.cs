using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var mode in new[] { "spill", "separate", "index" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(mode + ".xlsx");
    book.Calculate(true);
    Excel.Application app = book.Application();
    var price = app.Range["B2"];
    Console.WriteLine($"{mode} before {price.Dependents.Address} {book["F6"]} {book["F7"]}");
    book["B2"] = 250;
    book.Calculate(true);
    var affected = price.Dependents;
    Console.WriteLine($"after {affected.Address} sources for South {app.Range["F7"].Precedents.Address}");
    foreach (var i in new[] { 6, 7 }) {
        if (app.Intersect(affected, app.Range["F" + i]) != null)
            book["B" + i] = book["F" + i];
    }
    Console.WriteLine($"bills {book["B6"]} {book["B7"]} totals {book["F6"]} {book["F7"]}");
    book.Save(mode + "-cs.xlsx");
}
