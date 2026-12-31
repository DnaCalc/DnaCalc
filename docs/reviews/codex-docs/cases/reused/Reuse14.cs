using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;
foreach (var mode in new[] {"close", "keep", "object"}) {
    using var engine = new DnaCalcEngine();
    var setup = engine.NewWorkbook();
    var first = engine.NewWorkbook();
    if (mode != "keep") setup.Close();
    var last = engine.NewWorkbook();
    first["A1:B1"] = new object[,] {{"Paid", 150}};
    last["A1:B1"] = new object[,] {{"Draft", 300}};
    first["C1"] = "=B1*5";
    last["C1"] = "=B1*5";
    var app = last.Application();
    var active = app.ActiveWorkbook;
    Console.WriteLine($"{mode} {first.Application().ActiveWorkbook.FullName} {active.FullName}");
    var target = mode == "object" ? active : app.Workbooks[active.FullName];
    Excel.Worksheet sheet = (Excel.Worksheet)target.Worksheets[1];
    Console.WriteLine($"selected {sheet.Range["A1"].Value2}");
    sheet.Range["B1"].Value2 = 350;
    first.Save(mode + "-Paid.xlsx");
    last.Save(mode + "-Draft.xlsx");
    using var again = new DnaCalcEngine();
    foreach (var label in new[] {"Paid", "Draft"}) {
        var b = again.OpenWorkbook(mode + "-" + label + ".xlsx");
        Console.WriteLine($"{b["A1"]} {b["B1"]} {b["C1"]}");
    }
}
