using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var name in new[] {"explicit", "default"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("bank.xlsx");
    book.Calculate(true);
    Excel.Application app = book.Application();
    var records = app.Range["A2:A4"];
    var start = app.Range["B2"];
    var fields = new object[,] {{1, 2}, {2, 4}, {3, 1}};
    if (name == "explicit")
        records.TextToColumns(start, Other: true, OtherChar: "|", FieldInfo: fields,
                              DecimalSeparator: ".", ThousandsSeparator: ",");
    else
        records.TextToColumns(start, Other: true, OtherChar: "|", FieldInfo: fields);
    book.Calculate(true);
    Console.WriteLine($"{name} {app.Range["C2"].Value2} {app.Range["C2"].Text} {book["D7"]} {book["D8"]}");
    book.Save($"cs-{name}.xlsx");
}
