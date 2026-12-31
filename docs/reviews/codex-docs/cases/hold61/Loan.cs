using DnaCalc;

foreach (string label in new[] { "null", "empty" })
{
    using var engine = new DnaCalcEngine();
    object? Rate(double score)
    {
        if (score >= 680 && score < 700)
            return label == "empty" ? DnaCalcEmpty.Value : null;
        return score >= 700 ? 0.0925 : 0.115;
    }
    engine.Define("RATE_FOR", (double score) => Rate(score));
    engine.Define("CHECKED_RATE", (double score) =>
        score >= 680 && score < 700 ? DnaCalcError.ExcelErrorNA : Rate(score));
    var book = engine.OpenWorkbook("loan.xlsx");
    book.Calculate(true);
    Console.WriteLine(label);
    foreach (int row in new[] {5,6,7,8,9,10})
    {
        foreach (char col in "ABCDEFGH") Console.Write($"{book[$"{col}{row}"]}  ");
        Console.WriteLine();
    }
    book.Save($"cs-{label}.xlsx");
    book["A6"] = 712;
    book.Calculate(true);
    Console.WriteLine(book["D6"]);
    book.Save($"approved-cs-{label}.xlsx");
}
