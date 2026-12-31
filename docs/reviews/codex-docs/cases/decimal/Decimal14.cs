using DnaCalc;
using var engine = new DnaCalcEngine(locale: "de-DE");
engine.Define("SALES_TAX", (double net) => net * 0.15);
var book = engine.OpenWorkbook("decimal.xlsx");
book.Calculate(true);
for (int i=1; i<=3; i++) {
    foreach (char c in "ABCD") Console.Write($"{book[c.ToString()+i]}  ");
    Console.WriteLine();
}
book.Save("decimal-cs.xlsx");
