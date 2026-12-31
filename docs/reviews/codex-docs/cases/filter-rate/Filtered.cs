using DnaCalc;

foreach (var file in new[] {"filtered.xlsx", "cs-filtered.xlsx"}) {
    using var engine = new DnaCalcEngine();
    engine.Define("RATE_FOR", (double score) => score >= 700 ? 0.0925 : 0.115);
    var book = engine.OpenWorkbook(file);
    book.Calculate(true);
    Console.WriteLine(file);
    for (int row = 2; row <= 4; row++) {
        foreach (char column in "DEFGHI") Console.Write($"{book[$"{column}{row}"]} ");
        Console.WriteLine();
    }
    if (file == "filtered.xlsx") book.Save("cs-filtered.xlsx");
}
