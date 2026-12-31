using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

using var engine = new DnaCalcEngine();
var book = engine.OpenWorkbook("hire.xlsx");
Excel.Application app = book.Application();
var sheet = (Excel.Worksheet)app.ActiveSheet;
dynamic morning = sheet.Scenarios("Morning");
Console.WriteLine($"{book["B3"]} {book["B7"]} {morning.Values}");
morning.Show();
book.Calculate(true);
Console.WriteLine($"{book["B3"]} {book["B4"]} {book["B7"]} {book["B8"]}");
book.Save("cs.xlsx");
