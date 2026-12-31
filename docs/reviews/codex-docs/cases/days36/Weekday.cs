using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

using var engine = new DnaCalcEngine();
foreach (int year in new[] {1900,1904}) {
    var book = engine.OpenWorkbook($"bill-{year}.xlsx");
    book.Calculate(true);
    object day = book["A2"];
    book["B2"] = engine.WORKDAY(day,1);
    Excel.Application app = book.Application();
    book["C2"] = app.WorksheetFunction.WorkDay(day,1);
    book.Calculate(true);
    Console.WriteLine($"{year} {book["B2"]} {book["C2"]} {book["D2"]} {book["B3"]} {book["C3"]} {book["D3"]}");
    book.Save($"cs-1900-{year}.xlsx");
}
