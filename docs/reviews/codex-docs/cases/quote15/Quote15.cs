using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string mode in new[] {"first", "heading", "calculate"}) {
    using var engine = new DnaCalcEngine();
    var source = engine.OpenWorkbook("holdings.xlsx");
    if (mode == "heading") Console.WriteLine(source["A1"]);
    if (mode == "calculate") source.Calculate(true);
    Excel.Application app = source.Application();
    Console.WriteLine($"{mode} {app.Calculation} {app.CalculationState}");
    try {
        object amount = app.Evaluate("=IF(ISNUMBER(C2),C2+D2,NA())");
        Console.WriteLine($"{amount} {app.Range["A2"].Value2} {app.Range["C2"].Text}");
        var report = engine.NewWorkbook();
        report["A1"] = "Including fee";
        report["B1"] = amount;
        report.Save("cs-quote.xlsx");
    } catch (Exception error) {
        Console.WriteLine($"refused {error.Message}");
    }
    Console.WriteLine($"{source["A2"]} {source["C2"]}");
    if (source["C2"] is not DnaCalcUnsupported) throw new Exception("Expected refusal");
}
