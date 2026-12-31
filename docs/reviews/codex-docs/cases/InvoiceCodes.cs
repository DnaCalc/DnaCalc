using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string style in new[] {"Text", "General"}) {
    using var engine = new DnaCalcEngine();
    var invoice = engine.OpenWorkbook(style + ".xlsx");
    invoice["C3"] = "=A3*B3";
    Console.WriteLine($"{style} charge {invoice["C3"]} total {invoice["C4"]}");
    invoice.Save("cs-" + style + ".xlsx");
    using var check = new DnaCalcEngine();
    var copy = check.OpenWorkbook("cs-" + style + ".xlsx");
    copy.Calculate();
    Console.WriteLine($"Reopened {copy["C3"]} total {copy["C4"]}");
    copy.Application().Range["C3"].NumberFormat = "General";
    Console.WriteLine($"After format change {copy["C4"]}");
    copy["C3"] = "=A3*B3";
    Console.WriteLine($"After second assignment {copy["C4"]}");
}

using var sales = new DnaCalcEngine();
var book = sales.NewWorkbook();
book["A1:B2"] = new object[,] {{"0012",85},{"12",260}};
Excel.Application app = book.Application();
object values = app.Range["A1:B2"].Value2;
app.Range["D1:E2"].Value2 = values;
book["G1:H2"] = values;
book["A3"] = "=XLOOKUP(A2,A1:A2,B1:B2)";
book["D3"] = "=XLOOKUP(D2,D1:D2,E1:E2)";
book["G3"] = "=XLOOKUP(G2,G1:G2,H1:H2)";
Console.WriteLine($"Prices {book["A3"]} {book["D3"]} {book["G3"]}");
book.Save("cs-codes.xlsx");
using var fresh = new DnaCalcEngine();
var again = fresh.OpenWorkbook("cs-codes.xlsx");
again.Calculate();
Console.WriteLine($"Reopened {again["A3"]} {again["D3"]} {again["G3"]}");
