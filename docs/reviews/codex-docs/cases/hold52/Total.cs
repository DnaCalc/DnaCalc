using System;
using System.IO;
using DnaCalc;

foreach (var name in new[]{"close","guide","error","blank","zero","known"}) {
    Directory.SetCurrentDirectory(name);
    using var engine = new DnaCalcEngine();
    var prices = engine.OpenWorkbook("Prices.xlsx");
    prices.Calculate(true);
    var statement = engine.NewWorkbook();
    statement["A1:A6"] = new object[,] {{"Cash"},{"Share"},{"Credit"},{"Total"},{"Direct"},{"Count"}};
    for (var row=1;row<=3;row++) statement[$"B{row}"] = $"='[Prices.xlsx]Sheet1'!B{row}";
    statement["B4"] = "=IF(COUNT(B1:B3)=3,SUM(B1:B3),\"Hold\")";
    statement["B5"] = "=SUM('[Prices.xlsx]Sheet1'!B1:B3)";
    statement["B6"] = "=COUNT(B1:B3)";
    statement.Calculate(true);
    Console.WriteLine($"{name} {prices["B2"]} {prices["B4"]} {statement["B2"]} {statement["B4"]} {statement["B5"]} {statement["B6"]}");
    statement.Save("cs.xlsx");
    Directory.SetCurrentDirectory("..");
}
