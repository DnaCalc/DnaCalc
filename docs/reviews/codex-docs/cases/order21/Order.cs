using DnaCalc;

using var e = new DnaCalcEngine();
Console.WriteLine(e.XLOOKUP("milk", new[] { "bread", "milk" }, new[] { 18.5, 21.99 }));
var b = e.OpenWorkbook("py-order.xlsx");
string[] items = { "bread", "milk", "tea" };
object[] prices = { 18.5, DnaCalcEmpty.Value, 0 };
for (int row = 2; row <= 5; row++) {
    var item = b[$"C{row}"];
    var price = e.XLOOKUP(item, items, prices, 25);
    b[$"E{row}"] = 6 * ((bool)e.ISBLANK(price) ? 25 : (double)price);
    var f = e.Formula(b.Formula($"G{row}"));
    f["A2:A4"] = items;
    f["B2:B4"] = prices;
    f[$"C{row}"] = item;
    f[$"D{row}"] = 6;
    b[$"F{row}"] = f.Value;
    var missing = e.XLOOKUP(item, items, e.ISBLANK(prices), false);
    b[$"H{row}"] = 6 * ((bool)missing ? 25 : (double)price);
    Console.Write($"{item} {price} {e.ISBLANK(price)} ");
    foreach (var x in (object[,])b[$"E{row}:H{row}"]) Console.Write($"{x} ");
    Console.WriteLine();
}
b.Save("cs-order.xlsx");
var saved = e.OpenWorkbook("cs-order.xlsx");
foreach (var x in (object[,])saved["E6:H6"]) Console.Write($"{x} ");
Console.WriteLine();
