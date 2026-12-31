using DnaCalc;

using var engine = new DnaCalcEngine();
string expr = "=SUM(A1:A3)*B1";
DnaCalcFormula total = engine.Formula(expr);
total["A1:A3"] = new[] { 1.0, 2, 3 };
total["B1"] = 10;
Console.WriteLine($"Guide {total.Value}, shown as {total.Shown("0.00")}, from {string.Join(" and ", total.Reads)}");
var book = engine.NewWorkbook();
book["A1:A3"] = new[] { 1.0, 2, 3 };
book["B1"] = 10;
book["B2"] = expr;
foreach (var value in new object[] { "=3*5", 15 }) {
    total["A3"] = value;
    book["A3"] = value;
    Console.WriteLine($"{value} {total.Value} {book["B2"]}, problems {total.Problems.Count()}");
    if (value is string) {
        book["B3"] = total.Value;
        book["C2:C3"] = new[] { "Worksheet", "Preview" };
        book.Save("cs-units.xlsx");
    }
}
var saved = engine.OpenWorkbook("cs-units.xlsx");
Console.WriteLine($"Saved {saved["B2"]} {saved["B3"]}");
