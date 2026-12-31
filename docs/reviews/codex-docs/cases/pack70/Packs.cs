using DnaCalc;

static object Price(double units) =>
    units % 1 != 0 || units < 1 || units > 6 ? "Hold" : units * 75;
using var engine = new DnaCalcEngine();
engine.Define("PACK_FOR", (int units) => Price(units));
engine.Define("CHECK_FOR", (double units) => Price(units));
engine.Define("UNITS_SEEN", (int units) => units);
var book = engine.OpenWorkbook("orders.xlsx");
book.Calculate(true);
for (int row = 1; row <= 6; row++) {
    foreach (object cell in (object[,])book[$"A{row}:F{row}"]!)
        Console.Write($"{cell} ");
    Console.WriteLine();
}
book.Save("cs.xlsx");
foreach (double units in new double[] {1, 2, 3, 4, 5, 6, 7, 1.49, 1.5, 1.51, 2.49, 2.5, 2.51, 6.49, 6.5, 6.51}) {
    book["A2"] = units;
    foreach (object cell in (object[,])book["A2:E2"]!)
        Console.Write($"{cell} ");
    Console.WriteLine();
}
