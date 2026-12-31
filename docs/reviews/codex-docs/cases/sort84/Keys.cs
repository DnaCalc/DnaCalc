using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var key in new[] { "B2", "B3", "B4", "B2:B4" })
foreach (var direction in new[] { Excel.XlSortOrder.xlDescending, Excel.XlSortOrder.xlAscending })
foreach (var method in new[] { "default", "columns" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("orders.xlsx");
    var app = book.Application();
    var body = app.Range["A2:C4"];
    try {
        if (method == "default") body.Sort(app.Range[key], direction);
        else body.Sort(app.Range[key], direction, Orientation: Excel.XlSortOrientation.xlSortColumns);
        book.Calculate(true);
        Console.WriteLine($"{key} {direction} {method} first {book["A2"]} units {book["B5"]} due {book["C5"]}");
    } catch (Exception ex) {
        Console.WriteLine($"{key} {direction} {method} refused {ex.Message}");
    }
}
