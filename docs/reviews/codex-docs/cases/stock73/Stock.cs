using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string method in new[] { "kept", "again", "reverse" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("order.xlsx");
    Excel.Application app = book.Application();
    Excel.FormatCondition RuleAt(string address) => app.Range[address].FormatConditions[1];
    var large = RuleAt("B2:B4");
    var low = RuleAt("C2:C4");
    Console.WriteLine($"{method} {large.Formula1} {low.Formula1}");
    if (method == "reverse") {
        low.Delete();
        large.Delete();
    } else {
        large.Delete();
        if (method == "again") low = RuleAt("C2:C4");
        low.Delete();
    }
    book.Calculate(true);
    Console.WriteLine($"{app.Range["D2"].DisplayFormat.NumberFormat} {book["E2"]}");
    book.Save("cs-" + method + ".xlsx");
}
