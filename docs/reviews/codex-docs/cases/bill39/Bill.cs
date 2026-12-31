using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string trial in new[] { "missing", "division", "priced" })
{
    using var engine = new DnaCalcEngine();
    var book = engine.NewWorkbook();
    book["A1:D1"] = new object[,] { { "Live", "Value2", "Workbook", "One at a time" } };
    book["A2"] = 150;
    book["A4"] = 65;
    book["A6:B7"] = new object[,] { { "bread", 18.50 }, { trial == "priced" ? "milk" : "rice", 21.99 } };
    book["A3"] = trial == "division" ? "=1/0" : "=XLOOKUP(\"milk\",A6:A7,B6:B7)";
    Excel.Application app = book.Application();
    app.Range["A1:D7"].ColumnWidth = 17;
    foreach (var col in "ABCD")
        book[$"{col}5"] = $"=IFERROR(SUM({col}2:{col}4),\"Hold\")";

    object price = app.Range["A3"].Value2;
    Console.WriteLine($"{trial}: {book["A3"]} / {price} ({price.GetType().Name})");
    app.Range["B2:B4"].Value2 = app.Range["A2:A4"].Value2;
    book["C2:C4"] = book["A2:A4"];
    for (int i = 2; i <= 4; i++)
        app.Range[$"D{i}"].Value2 = app.Range[$"A{i}"].Value2;
    book.Calculate(true);
    Console.WriteLine($"Totals {book["A5"]} / {book["B5"]} / {book["C5"]} / {book["D5"]}");
    book.Save(trial + ".xlsx");
}
