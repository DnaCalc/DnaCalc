using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string method in new[] { "held", "again", "range" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("jobs.xlsx");
    var app = book.Application();
    Excel.Names names = app.ActiveWorkbook.Names;
    Excel.Name hours = names.Item("HoursWorked");
    Excel.Range cells = hours.RefersToRange;
    names.Item("LastWeek").Delete();
    app.Range["A1"].EntireRow.Insert();
    book["A1"] = "Friday";
    if (method == "again") hours = names.Item("HoursWorked");
    var target = method == "range" ? cells : hours.RefersToRange;
    target.Value2 = 8;
    book.Calculate(true);
    Console.WriteLine($"{method} {hours.Name} {book["D6"]} {book["D8"]}");
    book.Save("cs-" + method + ".xlsx");
}
