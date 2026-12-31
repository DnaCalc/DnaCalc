using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var across in new[] { false, true }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("pay.xlsx");
    Excel.Application app = book.Application();
    app.Range["A1:D4"].Copy();
    app.Range["A7"].PasteSpecial(Excel.XlPasteType.xlPasteAll,
        Excel.XlPasteSpecialOperation.xlPasteSpecialOperationNone, false, across);
    book.Calculate(true);
    var layout = across ? "across" : "down";
    foreach (var cell in across ? new[] { "B8", "C8", "D8" } : new[] { "B8", "B9", "B10" }) {
        bool red = Convert.ToInt32(app.Range[cell].DisplayFormat.Interior.Color) == 255;
        Console.WriteLine($"{layout} {cell} {book[cell]} {(red ? "HOLD" : "pay")}");
    }
    book.Save($"cs-{layout}.xlsx");
}
