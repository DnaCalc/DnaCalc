using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach(string action in new[]{"direct", "heading", "calculate"}) {
    using var engine = new DnaCalcEngine(now: new DateTime(2026,12,24,10,0,0));
    var bill = engine.OpenWorkbook("bill.xlsx");
    if(action == "heading") Console.WriteLine(bill["A1"]);
    if(action == "calculate") bill.Calculate();
    Excel.Application app = bill.Application();
    Excel.Range cell = app.Range["B3"];
    string date = app.Range["B1"].Text.ToString();
    object amount = cell.Value2;
    Console.WriteLine($"{action} {date} {amount} {cell.Text} {bill["B3"]} {cell.Value2}");
    var summary = engine.NewWorkbook();
    summary["A1"]="Due now";
    summary["B1"]=amount;
    summary.Save($"cs-{action}.xlsx");
}
