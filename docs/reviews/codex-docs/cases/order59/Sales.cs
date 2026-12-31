using DnaCalc;

foreach (string name in new[] { "amount", "units" }) {
    foreach (string[] entries in new[] { new[] { "5" }, new[] { "5", "2" }, new[] { "5", "-2" } }) {
        using var engine = new DnaCalcEngine();
        var book = engine.OpenWorkbook(name + ".xlsx");
        for (int i = 0; i < entries.Length; i++)
            book.Enter("A" + (5 + i), entries[i]);
        var file = "cs-" + name + "-" + string.Join("_", entries) + ".xlsx";
        Console.WriteLine($"{file} {book["E7"]} {book["E8"]} {book["E9"]}");
        book.Save(file);
    }
}
