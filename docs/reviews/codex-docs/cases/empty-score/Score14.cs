using DnaCalc;
using var engine = new DnaCalcEngine();
engine.Define("RATE_FOR", (double score) => score >= 700 ? 0.0925 : 0.115);
var loan = engine.OpenWorkbook("empty-score.xlsx");
loan.Calculate(true);
for (int i=1; i<=3; i++) {
    foreach (char c in "DEFGH") Console.Write($"{loan[c.ToString()+i]}  ");
    Console.WriteLine();
}
loan.Save("empty-cs.xlsx");
