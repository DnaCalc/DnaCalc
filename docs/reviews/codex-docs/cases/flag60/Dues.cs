using DnaCalc;

using var engine = new DnaCalcEngine();
engine.Define("FLAG_TEXT", (string paid) => paid);
engine.Define("BALANCE_FOR", (double amount, bool paid) => paid ? 0 : amount);
var book = engine.OpenWorkbook("export.xlsx");
book.Calculate(true);
for (int row = 1; row <= 5; row++) {
    foreach (object cell in (object[,])book[$"A{row}:H{row}"]!)
        Console.Write($"{cell} ");
    Console.WriteLine();
}
book.Save("cs.xlsx");
