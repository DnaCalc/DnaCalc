using DnaCalc;

foreach (var file in new[] { "returned", "partial", "kept" })
{
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(file + ".xlsx");
    book.Calculate(true);
    for (int row = 3; row <= 6; row++)
    {
        var address = "D" + row;
        var steps = book.Steps(address).Where(s => s.Depth == 1).ToArray();
        var fn = row < 5 ? "SUMIF" : "AVERAGEIF";
        var result = engine.Call(fn, steps[0].Value, steps[1].Value, steps[2].Value);
        Console.WriteLine($"{file} {book.Formula(address)} gives {book[address]}");
        Console.WriteLine($"{steps[2].Text} contains {string.Join(", ", ((object[,])steps[2].Value!).Cast<object>())}");
        Console.WriteLine($"From steps {result}");
        book["E" + row] = result;
    }
    Console.WriteLine($"Due {book["D8"]} {book["E8"]} {book["F8"]}");
    book.Save("cs-" + file + ".xlsx");
}
