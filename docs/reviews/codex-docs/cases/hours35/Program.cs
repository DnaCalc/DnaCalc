using DnaCalc;
using var engine = new DnaCalcEngine();
var received = new SortedSet<int>();
engine.Define("TIME_FEE", (int hours) => {
    received.Add(hours);
    return 150.0 * hours;
});
var book = engine.OpenWorkbook("hours.xlsx");
book.Calculate(true);
for (int n = 2; n <= 4; n++) {
    foreach (char col in "CDEFGH") Console.Write($"{book[col.ToString()+n]} ");
    Console.WriteLine();
}
for (int n = 7; n <= 10; n++) Console.WriteLine($"{book["A"+n]} {book["B"+n]}");
Console.WriteLine("Received " + string.Join(", ", received));
book.Save("dotnet.xlsx");
var again = engine.OpenWorkbook("dotnet.xlsx");
again.Calculate(true);
Console.WriteLine($"Reopened {again["E4"]} {again["F4"]} {again["G4"]} {again["H4"]}");
