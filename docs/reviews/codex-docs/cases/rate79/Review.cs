using DnaCalc;
using Excel = Microsoft.Office.Interop.Excel;

foreach (string file in new[] { "direct.xlsx", "fallback.xlsx", "cell.xlsx", "plain.xlsx" }) {
    using var engine = new DnaCalcEngine();
    engine.Define("RATE_FOR", (double score) => score >= 700 ? 0.0925 : 0.115);
    var book = engine.OpenWorkbook(file);
    book.Calculate(true);
    Excel.Application app = book.Application();
    string[] decisions = new string[4];
    decisions[0] = "Decision";
    for (int row = 2; row <= 4; row++) {
        var color = app.Range[$"B{row}"].DisplayFormat.Interior.Color;
        decisions[row - 1] = Convert.ToInt32(color) == 255 ? "HOLD" : "SEND";
        Console.WriteLine($"{file} {row} {book[$"F{row}"]} {decisions[row - 1]}");
    }
    for (int i = 0; i < 4; i++) book[$"G{i+1}"] = decisions[i];
    book.Save("cs-" + file);
}
