using DnaCalc;

using var e = new DnaCalcEngine();
var b = e.OpenWorkbook("py-branches.xlsx");
for (int row = 2; row <= 3; row++) {
    object extra = row == 2 ? (object)0 : b["B4"];
    object[] sales = { 100, -25, extra, 200, -35, 120 };
    b[$"C{row}"] = e.AGGREGATE(9, 6, sales);
    b[$"D{row}"] = e.AGGREGATE(9, 6, new DnaCalcCells(sales));
    b[$"F{row}"] = e.AGGREGATE(14, 6, sales, 1);
    foreach (var cell in (object[,])b[$"C{row}:G{row}"]) Console.Write($"{cell} ");
    Console.WriteLine();
}
b.Save("cs-branches.xlsx");
