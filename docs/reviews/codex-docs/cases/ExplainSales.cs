using System;
using DnaCalc;

using var engine = new DnaCalcEngine();
var sheet = engine.NewWorkbook();
var sales = new double[] {100, 200, 300};
sheet["B1:B3"] = sales;
sheet["X1"] = 75;
foreach (var text in new[] {"=LET(x,B1,y,B3,SUM(x:y))", "=LET(first,B1,last,B3,SUM(first:last))"}) {
    var preview = engine.Formula(text);
    preview["B1:B3"] = sales;
    preview["X1"] = 75;
    sheet["D1"] = text;
    Console.WriteLine($"{text} preview {preview.Value} from {string.Join(", ",preview.Reads)} workbook {sheet["D1"]}");
}
sheet["A1:A3"] = new double[] {100, 900, 200};
foreach (var text in new[] {"=SUM((A1,A3))", "=SUM(A1,A3)"}) {
    sheet["B1"] = text;
    Console.WriteLine($"{text} total {sheet["B1"]}");
    try {
        foreach (var step in sheet.Steps("B1")) Console.WriteLine($"{step.Text} = {step.Value}");
    } catch (DnaCalcException error) { Console.WriteLine(error.Message); }
}
