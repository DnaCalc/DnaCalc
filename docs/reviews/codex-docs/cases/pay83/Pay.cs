using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string mode in new[] { "down", "row" }) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("pay.xlsx");
    Excel.Range area = book.Application().Range["A2:C2"];
    if (mode == "down") area.Insert(-4121);
    else area.EntireRow.Insert();
    book.Calculate(true);
    Console.WriteLine($"{mode} {book["C3"]} {book["C4"]} {book["C5"]}");
    book.Save("cs-" + mode + ".xlsx");
}
