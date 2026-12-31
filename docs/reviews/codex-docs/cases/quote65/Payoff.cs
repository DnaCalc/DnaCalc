using DnaCalc;
using var engine = new DnaCalcEngine();
var book = engine.OpenWorkbook("review.xlsx");
book.Calculate(true);
var shown = book.Formula("B2");
Console.WriteLine($"{shown} {book["B2"]} {book["E2"]}");
foreach (var step in book.Steps("B2"))
    Console.WriteLine($"{new string(' ', 2 * step.Depth)}{step.Text} = {step.Value}");
book["B2"] = shown;
book.Calculate(true);
Console.WriteLine($"{book.Formula("B2")} {book["B2"]} {book["E2"]}");
book.Save("cs.xlsx");
