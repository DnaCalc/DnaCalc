using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string method in new[] { "kept", "again", "before", "sort" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("dispatch.xlsx");
    Excel.Application app = book.Application();
    dynamic tea = app.Range["A3"].Comment;
    Console.WriteLine($"{method} {tea.Text()}");
    if (method == "before") tea.Text("PAID - send");
    app.Range["A2:C4"].Sort(app.Range["B2"], Excel.XlSortOrder.xlDescending, Orientation: (Excel.XlSortOrientation)1);
    if (method == "again") {
        if ((string)book["A2"] != "Tea") throw new Exception("Unexpected order");
        tea = app.Range["A2"].Comment;
    }
    if (method == "kept" || method == "again") {
        Console.WriteLine($"after sort {tea.Text()}");
        tea.Text("PAID - send");
    }
    book.Calculate(true);
    book.Save("cs-" + method + ".xlsx");
}
