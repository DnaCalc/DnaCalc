using System;
using DnaCalc;

foreach (var mode in new[]{"first","save","full","range","sum"}) {
    using var engine = new DnaCalcEngine();
    var prices = engine.OpenWorkbook("Sales.xlsx");
    var order = engine.NewWorkbook();
    order["A1:B2"] = new object[,] {{"Product","Milk"},{"Units",3}};
    order["A3:A4"] = new object[,] {{"Price"},{"Due"}};
    order["B3"] = "=XLOOKUP(B1,'[Sales.xlsx]Sheet1'!A2:A4,'[Sales.xlsx]Sheet1'!B2:B4,\"Hold\")";
    order["B4"] = "=IF(ISNUMBER(B3),B2*B3,\"Hold\")";
    if (mode == "sum") {
        order["A5"] = "Check";
        order["B5"] = "=SUM('[Sales.xlsx]Sheet1'!B2:B4)";
    }
    if ((double)order["B4"] != 450) throw new Exception("Wrong initial bill");
    if (mode != "first") order.Save($"cs-milk-{mode}.xlsx");
    order["B1"] = "Tea";
    if (mode == "full") order.Calculate(true);
    if (mode == "range") Console.WriteLine(order.Application().Range["B4"].Value2);
    Console.WriteLine($"{mode} {prices["B4"]} {order["B3"]} {order["B4"]}");
    order.Save($"cs-tea-{mode}.xlsx");
}
