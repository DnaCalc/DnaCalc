using System;
using System.Linq;
using DnaCalc;

foreach (var mode in new[]{"read","full","label","range","rewrite"}) {
    using (var setup = new DnaCalcEngine()) {
        var book = setup.NewWorkbook();
        book["A1:B1"] = new object[,] {{"Price",150}};
        book.Save("Prices.xlsx");
    }
    using var engine = new DnaCalcEngine();
    var prices = engine.OpenWorkbook("Prices.xlsx");
    var order = engine.NewWorkbook();
    const string link = "='[Prices.xlsx]Sheet1'!$B$1";
    order["A1:A3"] = new object[,] {{"Price"},{"Units"},{"Due"}};
    order["B1"] = link;
    order["B2"] = 3;
    order["B3"] = "=B1*B2";
    var first = order["B3"];
    prices["B1"] = 250;
    prices.Calculate(true);
    prices.Save("Prices.xlsx");
    if (mode == "label") Console.WriteLine(order.Application().Range["A1"].Text);
    if (mode == "range") Console.WriteLine(order.Application().Range["B3"].Value2);
    if (mode == "rewrite") order["B1"] = link;
    if (mode != "read") order.Calculate(true);
    Console.WriteLine($"{mode} {first} {prices["B1"]} {order["B1"]} {order["B3"]} {order.Steps("B3").Last().Value}");
    order.Save($"cs-{mode}.xlsx");
}
