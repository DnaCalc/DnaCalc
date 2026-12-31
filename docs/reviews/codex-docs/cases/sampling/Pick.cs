using System;
using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

using var engine = new DnaCalcEngine(seed:7);
var book = engine.NewWorkbook();
Excel.Application app = book.Application();
book["B1"] = 1000;
string text = "=RANDBETWEEN(1,B1)";
book["E1"] = text;
var formula = engine.Formula(text);
formula["B1"] = 1000;
var rows = new object[20,4];
for (int i=0;i<20;i++) {
    book.Calculate(true);
    rows[i,0] = app.Evaluate(text);
    rows[i,1] = engine.RANDBETWEEN(1,1000);
    rows[i,2] = formula.Value;
    rows[i,3] = book["E1"];
}
book["A3:D22"] = rows;
foreach (char c in "ABCD") {
    book[$"{c}23"] = $"=ROWS(UNIQUE({c}3:{c}22))";
    Console.WriteLine($"{c} first {book[$"{c}3"]}, distinct {book[$"{c}23"]}");
}
book.Save("cs-seven.xlsx");
