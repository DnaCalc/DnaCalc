using DnaCalc;
foreach (string name in new[] {"batch", "prior", "tag"})
foreach (int year in new[] {2026, 2027, 2028}) {
    DateTime day = (year == 2026 ? new DateTime(2026,12,31) : new DateTime(year,1,1)).AddHours(12);
    using DnaCalcEngine e = new(now:day, processor:DnaCalcProcessor.Amd);
    var b = e.OpenWorkbook(name+"2026.xlsx");
    b.Calculate(true);
    var codes = new[] {(string)b["A2"], (string)b["A3"]};
    double[] charges = {750, 250};
    Console.Write($"{name} {year} {b["B4"]} {b["C4"]} {b["D4"]}");
    foreach (var key in codes) Console.Write($" {e.SUMIF(codes,key,charges)}");
    foreach (var key in codes) Console.Write($" {e.XLOOKUP(key,codes,charges)}");
    Console.WriteLine();
    b.Save($"cs-{name}{year}.xlsx");
}
