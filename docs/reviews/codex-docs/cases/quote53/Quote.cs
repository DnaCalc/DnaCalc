using System;
using System.Globalization;
using DnaCalc;

CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
using DnaCalcEngine engine = new();
foreach (double amount in new[] {1200, 1200.50, 1201.50})
    Console.WriteLine($"{amount} {engine.PMT(0,4,-amount)} {engine.PMT(0,4,-amount):F2}");

var book = engine.OpenWorkbook("python.xlsx");
string quote = $"{book["B4"]:F2}";
book["B6"] = double.Parse(quote);
Console.WriteLine($"Quote {quote} Status {book["B8"]}");
book.Save("dotnet.xlsx");
