using System;
using DnaCalc;

static DnaCalcEngine Register() {
    var engine = new DnaCalcEngine();
    engine.Define("READ_ID", (int id) => (double)id);
    engine.Define("FULL_ID", (long id) => (double)id);
    return engine;
}

static void Show(DnaCalcWorkbook book) {
    for (int i=1; i<=4; i++)
        Console.WriteLine($"{book["A"+i]}   {book["B"+i]}   {book["C"+i]}   {book["D"+i]}");
    Console.WriteLine($"Last shipment   {book["B5"]}   {book["C5"]}");
}

using (var engine = Register()) {
    var b = engine.NewWorkbook();
    b["A1:A4"] = new double[] {2147483647,2147483648,2200000000,2600000000};
    b["D1:D4"] = new double[] {85,140,200,375};
    for(int row=1;row<=4;row++) {
        b[$"B{row}"]=$"=READ_ID(A{row})";
        b[$"C{row}"]=$"=FULL_ID(A{row})";
    }
    b["B5"]="=XLOOKUP(B4,B1:B4,D1:D4)";
    b["C5"]="=XLOOKUP(C4,C1:C4,D1:D4)";
    Show(b);
    b.Save("shipments.xlsx");
}
using var verify = Register();
var again = verify.OpenWorkbook("shipments.xlsx");
again.Calculate(true);
Show(again);
