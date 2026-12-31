using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

using var engine = new DnaCalcEngine();
var north = engine.NewWorkbook();
var south = engine.NewWorkbook();
north["B2:B3"] = new double[] {100, 200};
south["B2:B3"] = new double[] {400, 500};
var a = north.Application();
var b = south.Application();
Excel.Range x = a.Range["B2:B3"];
Excel.Range y = b.Range["B2:B3"];
void Show(Excel.Range r) {
    foreach (object v in (Array)r.Value2) Console.WriteLine(v);
}
Show(x);
Show(y);
var report = engine.NewWorkbook();
report["A1:D1"] = new object[,] {{"Via", "North + South", "South + North", "Values"}};
foreach (var (row, label, app) in new[] {(2, "North", a), (3, "South", b)}) {
    var f = app.WorksheetFunction;
    var first = f.Sum(x, y);
    var reverse = f.Sum(y, x);
    var values = f.Sum(x.Value2, y.Value2);
    Console.WriteLine($"{label} {first} {reverse} {values}");
    report[$"A{row}:D{row}"] = new object[,] {{label, first, reverse, values}};
}
Show(x);
Show(y);
report.Save("cs-totals.xlsx");
