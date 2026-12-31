using DnaCalc;

foreach (string source in new[] { "orders", "lookup" }) {
    foreach (string mode in new[] { "direct", "repeat" }) {
        using var engine = new DnaCalcEngine();
        var book = engine.OpenWorkbook(source + ".xlsx");
        if (mode == "repeat") book.Enter("C3", book.Formula("C3"));
        book.Enter("A5", "Milk");
        book.Enter("B5", "4");
        Console.WriteLine($"{source} {mode} {book.Formula("C3")} {book["C5"]} {book["F7"]} {book["F8"]}");
        book.Save($"{source}-cs-{mode}.xlsx");
    }
}
