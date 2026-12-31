using System;
using DnaCalc;
using DnaCalcEngine engine = new(locale: "de-DE");
engine.Define("SALES_TAX", (double net) => net * 0.15);
DnaCalcWorkbook book = engine.NewWorkbook();
book["A1:A3"] = new object[] {"1.200", "1.200,00", 1200};
for (int row = 1; row <= 3; row++) {
    book[$"B{row}"] = $"=VALUE(A{row})";
    book[$"C{row}"] = $"=SALES_TAX(A{row})";
    book[$"D{row}"] = $"=SALES_TAX(B{row})";
    Console.WriteLine($"{book[$"A{row}"]} {book[$"B{row}"]} {book[$"C{row}"]} {book[$"D{row}"]}");
}
book.Save("tax-cs.xlsx");
