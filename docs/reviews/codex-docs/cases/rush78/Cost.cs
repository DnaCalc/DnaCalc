using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string how in new[] { "insert", "cut", "row" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("loads.xlsx");
    Excel.Application app = book.Application();
    if (how == "insert") app.Range["A2:C2"].Insert(-4121);
    if (how == "cut") app.Range["A3:C3"].Cut(app.Range["A7"]);
    if (how == "row") app.Range["A2"].EntireRow.Insert();
    book.Calculate(true);
    Console.WriteLine($"{how} {app.Range["E5"].Formula2}");
    for (int i = 3; i <= 7; ++i)
        Console.WriteLine($"{book[$"D{i}"]} {book[$"E{i}"]} {book[$"F{i}"]}");
    book.Save("cs-" + how + ".xlsx");
}
