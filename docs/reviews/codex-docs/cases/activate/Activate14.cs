using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;
foreach (var (region, units) in new[] { ("North", 100), ("South", 200) }) {
    using var engine = new DnaCalcEngine();
    var book = engine.NewWorkbook();
    book["A1:B1"] = new object[,] {{ "Units", "Charge" }};
    book["A2"] = units;
    book["B2"] = "=A2*10";
    book.Save(region + ".xlsx");
}
foreach (var mode in new[] {"activate", "direct"}) {
    using var engine = new DnaCalcEngine();
    var north = engine.OpenWorkbook(Path.GetFullPath("North.xlsx"));
    var south = engine.OpenWorkbook(Path.GetFullPath("South.xlsx"));
    var app = north.Application();
    Excel.Workbook target = app.Workbooks["South.xlsx"];
    Console.WriteLine($"{mode} selected {target.Name}");
    if (mode == "activate") {
        target.Activate();
        app.Range["A2"].Value2 = 250;
    } else {
        Excel.Worksheet sheet = (Excel.Worksheet)target.Worksheets[1];
        sheet.Range["A2"].Value2 = 250;
    }
    Console.WriteLine($"active {app.ActiveWorkbook.Name}");
    north.Save(mode + "-North.xlsx");
    south.Save(mode + "-South.xlsx");
    using var again = new DnaCalcEngine();
    foreach (var region in new[] {"North", "South"}) {
        var b = again.OpenWorkbook(mode + "-" + region + ".xlsx");
        Console.WriteLine($"{region} {b["A2"]} {b["B2"]}");
    }
}
