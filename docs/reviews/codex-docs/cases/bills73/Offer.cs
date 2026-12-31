using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string method in new[] { "column", "again", "range" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("bills.xlsx");
    Excel.Worksheet sheet = (Excel.Worksheet)book.Application().ActiveSheet;
    Excel.ListColumns columns = sheet.ListObjects["Bills"].ListColumns;
    Excel.ListColumn offer = columns["Offer"];
    var cells = offer.DataBodyRange;
    columns["Estimate"].Delete();
    if (method == "again") offer = columns["Offer"];
    var target = method == "range" ? cells : offer.DataBodyRange;
    target.ClearContents();
    book.Calculate(true);
    Console.WriteLine($"{method} {offer.Name} {book["B8"]}");
    book.Save("cs-" + method + ".xlsx");
}
