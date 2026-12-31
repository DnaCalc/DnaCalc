using DnaCalc;

foreach (string mode in new[] {"daily", "lines", "amounts", "north", "hidden"})
{
    Directory.SetCurrentDirectory(mode);
    using var engine = new DnaCalcEngine();
    var orders = engine.OpenWorkbook("Orders.xlsx");
    orders.Calculate(true);
    var invoice = engine.NewWorkbook();
    invoice["A1:A6"] = new object[,] {{"Invoice"}, {"Subtotal 109"}, {"Subtotal 9"},
                                     {"Aggregate"}, {"Source total"}, {"Difference"}};
    invoice["B2"] = "=SUBTOTAL(109,'[Orders.xlsx]Sheet1'!B2:B7)";
    invoice["B3"] = "=SUBTOTAL(9,'[Orders.xlsx]Sheet1'!B2:B7)";
    invoice["B4"] = "=AGGREGATE(9,1,'[Orders.xlsx]Sheet1'!B2:B7)";
    invoice["B5"] = "='[Orders.xlsx]Sheet1'!B9";
    invoice["B6"] = "=B2-B5";
    invoice.Application().Range["A1:B6"].ColumnWidth = 18;
    invoice.Application().Range["A2:B2"].Font.Bold = true;
    invoice.Calculate(true);
    Console.WriteLine($"{mode} {orders["Sheet1!B9"]} {orders["Check!A1"]} {invoice["B2"]} {invoice["B3"]} {invoice["B4"]} {invoice["B5"]} {invoice["B6"]}");
    invoice.Save("cs.xlsx");
    Directory.SetCurrentDirectory("..");
}
