using DnaCalc;

using DnaCalcEngine e = new();
var items = new object[,] {{"Milk"}, {"Bread"}};
var amounts = new double[,] {{100, 150}, {75, 0}};
var book = e.OpenWorkbook("milk.xlsx");
foreach (var (name, second) in new[] {("milk",false), ("both",true), ("again",false)}) {
    book["D3"] = second;
    book.Calculate(true);
    var order = e.FILTER(items, new object[,] {{true}, {second}});
    var result = e.XLOOKUP(order, items, amounts);
    Console.Write($"{name} {order.GetType()} {e.SUM(result)}");
    foreach (object cell in (object[,])book["B5:B9"]) Console.Write($" {cell}");
    Console.WriteLine();
    double total = 0;
    for (int i = 0; i < (second ? 2 : 1); ++i)
        total += (double)e.SUM(e.XLOOKUP(items[i,0], items, amounts));
    Console.WriteLine($"each {total}");
    book.Save($"cs-{name}.xlsx");
}
