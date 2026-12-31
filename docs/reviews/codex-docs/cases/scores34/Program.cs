using DnaCalc;
foreach (string locale in new[] {"de-DE", "en-US"}) {
    using var engine = new DnaCalcEngine(locale: locale);
    var received = new System.Collections.Generic.SortedSet<double>();
    engine.Define("RATE_FOR", (double score) => {
        received.Add(score);
        return score >= 700 ? 0.0925 : 0.115;
    });
    var book = engine.OpenWorkbook("py-" + locale + ".xlsx");
    book.Calculate(true);
    Console.WriteLine(locale);
    for (int n = 2; n <= 4; n++) {
        foreach (char col in "ABCDEFGH") Console.Write($"{book[col.ToString()+n]} ");
        Console.WriteLine();
    }
    Console.WriteLine("Scores received: " + string.Join(", ", received));
    book.Save("cs-" + locale + ".xlsx");
}
