using DnaCalc;
using System;
using System.Linq;

using DnaCalcEngine engine = new();
int calls = 0;
engine.Define("RATE_FOR", (double score) => {
    calls++;
    return score >= 700 ? 0.0925 : 0.115;
});
DnaCalcWorkbook book = engine.OpenWorkbook("loan.xlsx");
foreach (int score in new[] {640, 712}) {
    book["B3"] = score;
    book["D1"] = "=RATE_FOR(B3)";
    book["D2"] = "=PMT(D1/12,B2,-B1)";
    Console.WriteLine($"{score} {book["B4"]} {book["B5"]} {book["D1"]} {book["D2"]}");
    foreach (var cell in new[] {"B4", "B5", "D1", "D2"}) {
        int start = calls;
        try {
            Console.WriteLine(cell + " " + string.Join(", ", book.Steps(cell).Select(s => $"{s.Text} = {s.Value}")));
        } catch (DnaCalcException why) {
            Console.WriteLine(cell + " " + why.Message);
        }
        Console.WriteLine($"Extra calls {calls-start}");
    }
    var preview = engine.Formula(book.Formula("B4")!);
    preview["B1:B3"] = book["B1:B3"];
    int prior = calls;
    Console.WriteLine("Standalone " + string.Join(", ", preview.Steps.Select(s => $"{s.Text} = {s.Value}")));
    Console.WriteLine($"Extra calls {calls-prior}");
}
