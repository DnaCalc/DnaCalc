using System;
using DnaCalc;

foreach (var name in new[] { "manual.xlsx", "auto.xlsx" })
{
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(name);
    book["B3"] = 0.115;
    Console.Write($"{name} {book["B4"]:F2}");
    book.Calculate();
    Console.WriteLine($" {book["B4"]:F2}");
}
foreach (var name in new[] { "standard.xlsx", "epoch.xlsx" })
{
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(name);
    book["A1"] = new DateTime(2026,12,24);
    book["B1"] = "=DATE(2026,12,24)";
    book["C1"] = "=TEXT(A1,\"yyyy-mm-dd\")";
    book["D1"] = "=A1-B1";
    Console.WriteLine($"{name} {book["C1"]} {book["D1"]}");
}
using var session = new DnaCalcEngine();
var draws = session.NewWorkbook();
draws["A1"]="=RAND()";
draws["A2"]="=RANDBETWEEN(1,1000000)";
draws["A3"]="=RANDARRAY(2)";
Console.WriteLine($"{draws["A1"]} {draws["A2"]} {draws["A3"]} {draws["A4"]}");
