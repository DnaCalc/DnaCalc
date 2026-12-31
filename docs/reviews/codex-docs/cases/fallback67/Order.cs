using DnaCalc;

foreach (var name in new[] {"order","higher","pending"}) {
    using DnaCalcEngine e = new();
    var b = e.OpenWorkbook(name+".xlsx");
    b.Calculate(true);
    var prices = e.XLOOKUP(b["C2:C4"], b["A2:A3"], b["B2:B3"], b["E2"]);
    Console.Write($"{name} {e.SUMPRODUCT(b["D2:D4"], prices)}");
    foreach (object cell in (object[,])b["B6:B10"]) Console.Write($" {cell}");
    Console.WriteLine();
    try { Console.WriteLine(b.Steps("B6").Last().Value); }
    catch (DnaCalcException ex) { Console.WriteLine($"steps refused {ex.Message}"); }
    b.Save("cs-"+name+".xlsx");
}
