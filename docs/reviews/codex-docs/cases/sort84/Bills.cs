using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var kind in new[] { "default", "rows", "columns", "up", "upColumns" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("orders.xlsx");
    var app = book.Application();
    var data = app.Range["A2:C4"];
    var units = app.Range["B2"];
    var descending = Excel.XlSortOrder.xlDescending;
    if (kind == "up") {
        data.Sort(units);
    } else if (kind == "upColumns") {
        data.Sort(units, Orientation: Excel.XlSortOrientation.xlSortColumns);
    } else if (kind == "default") {
        var sort = data.GetType().GetMethod("Sort");
        var orientation = sort!.GetParameters()[10];
        Console.WriteLine($"{orientation.Name} defaults to {orientation.DefaultValue}");
        data.Sort(units, descending);
    } else if (kind == "rows") {
        data.Sort(units, descending, Orientation: Excel.XlSortOrientation.xlSortRows);
    } else {
        data.Sort(units, descending, Orientation: Excel.XlSortOrientation.xlSortColumns);
    }
    book.Calculate(true);
    Console.WriteLine($"{kind} first {book["A2"]} units {book["B5"]} due {book["C5"]}");
    book.Save(kind + ".xlsx");
}
