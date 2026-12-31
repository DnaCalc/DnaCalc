using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var mode in new[] {"active","explicit"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook("prices.xlsx");
    var app = book.Application();
    Excel.Worksheet first = (Excel.Worksheet)app.ActiveSheet;
    Console.WriteLine($"Reopened {first.Name} {first.Visible}");
    if (mode=="explicit") ((Excel.Worksheet)app.ActiveWorkbook.Worksheets["Approved"]).Activate();
    ((Excel.Worksheet)app.ActiveSheet).Range["B2"].Value2 = 175;
    Console.WriteLine($"{mode} {book["Estimate!B2"]} {book["Approved!B2"]}");
    book.Save("cs-"+mode+".xlsx");
}
