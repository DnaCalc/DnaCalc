using DnaCalc;

foreach (string mode in new[] { "manual", "calculate", "auto" })
{
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook((mode == "auto" ? mode : "manual") + ".xlsx");
    book["B6"] = 100000;
    book["B3"] = 0.115;
    if (mode == "calculate") book.Calculate();
    Console.WriteLine($"{mode} Payment {book["B4"]}");
    foreach (string cell in new[] { "B1", "B4" })
        foreach (var step in book.Steps(cell))
            Console.WriteLine($"{cell} {step.Text} {step.Value}");
    book["B7"] = Math.Round((double)book.Steps("B4").Last().Value, 2);
    book.Save("cs-" + mode + ".xlsx");
    Console.WriteLine($"Saved {book["B4"]} {book["B7"]} {book["B8"]}");
}
