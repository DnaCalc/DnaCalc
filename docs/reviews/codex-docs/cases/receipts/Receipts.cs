using System;
using System.Linq;
using DnaCalc;

static DnaCalcEngine Register() {
    var engine = new DnaCalcEngine();
    engine.Define("DAY_SUM", (double[] sales) => sales.Sum());
    engine.Define("ALL_SUM", (double[,] sales) => sales.Cast<double>().Sum());
    engine.Define("DAY_COUNT", (object[] sales) => sales.Length);
    return engine;
}

static void Show(DnaCalcWorkbook book) {
    for (int i=1; i<=3; i++)
        Console.WriteLine($"Row {i}   {book["C"+i]}   {book["D"+i]}   {book["E"+i]}   {book["F"+i]}");
}

using (var engine = Register()) {
    var b = engine.NewWorkbook();
    b["A1:B3"] = new double[,] {{100,150},{200,250},{300,350}};
    int row=0;
    foreach (var source in new[]{"A1:B3","A1:B1","A1:A3"}) {
        row++;
        b[$"C{row}"]=$"=DAY_SUM({source})";
        b[$"D{row}"]=$"=ALL_SUM({source})";
        b[$"E{row}"]=$"=SUM({source})";
        b[$"F{row}"]=$"=DAY_COUNT({source})";
    }
    Show(b);
    b.Save("receipts.xlsx");
}
using var verify = Register();
var again = verify.OpenWorkbook("receipts.xlsx");
again.Calculate(true);
Show(again);
