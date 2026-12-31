using DnaCalc;
foreach (string name in new[] {"whole","tenths","hundredths","normal"}) {
    using var engine = new DnaCalcEngine();
    var book = engine.OpenWorkbook(name + ".xlsx");
    book.Calculate(true);
    Console.WriteLine($"{name} {book["B3"]} {book["B4"]} {book["B5"]}");
    foreach (string cell in new[] {"B3","B4","B5"})
        foreach (DnaCalcFormulaStep step in book.Steps(cell))
            Console.WriteLine($"{new string(' ',2 * step.Depth)}{step.Text} = {step.Value:0.####}");
}
