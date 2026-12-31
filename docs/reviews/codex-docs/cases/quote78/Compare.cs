using DnaCalc;

foreach (var file in new[] { "loan.xlsx", "direct.xlsx", "plain.xlsx" })
{
    using var engine = new DnaCalcEngine();
    engine.Define("RATE_FOR", (double score) => score >= 700 ? 0.0925 : 0.115);
    var book = engine.OpenWorkbook(file);
    book.Calculate(true);
    Console.WriteLine($"{file} {book["B5"]}");
    for (int row = 3; row <= 5; row++)
        Console.WriteLine($"{book[$"D{row}"]} {book[$"F{row}"]} {book[$"G{row}"]}");
    book.Save("cs-" + file);
}
