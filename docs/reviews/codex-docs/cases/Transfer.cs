using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (var method in new[] {"Copy","Value2"}) {
    using var engine = new DnaCalcEngine();
    var sales = engine.NewWorkbook();
    var summary = engine.NewWorkbook();
    sales["A1:B2"] = new double[,] {{50,80},{200,120}};
    summary["C1:C2"] = new double[] {10,30};
    Excel.Range original = sales.Application().Range["B1:B2"];
    Excel.Range source = sales.Application().Range["A1:A2"];
    Excel.Range target = summary.Application().Range["C1:C2"];
    Console.WriteLine($"{method} {original.Address} {source.Address} {target.Address}");
    if(method=="Copy") source.Copy(target);
    else target.Value2 = source.Value2;
    sales.Save(method + "-sales.xlsx");
    summary.Save(method + "-summary.xlsx");
    using var check = new DnaCalcEngine();
    var one = check.OpenWorkbook(method + "-sales.xlsx");
    var two = check.OpenWorkbook(method + "-summary.xlsx");
    Console.WriteLine($"Sales B {one["B1"]} {one["B2"]} Summary C {two["C1"]} {two["C2"]}");
}
