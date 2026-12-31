using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

using var engine = new DnaCalcEngine();
var book = engine.OpenWorkbook("orders.xlsx");
Excel.Application app = book.Application();
book.Calculate(true);
Console.WriteLine(book["C7"]);
app.Range["A1:C5"].Subtotal(1, Excel.XlConsolidationFunction.xlSum, new int[]{3}, true, false);
book.Calculate(true);
Console.WriteLine(book["C10"]);
app.Range["A1:C8"].RemoveSubtotal();
book.Calculate(true);
Console.WriteLine(book["C7"]);
book.Save("cs-remove.xlsx");
