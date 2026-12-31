using DnaCalc;

foreach (ulong seed in new ulong[] {0, 1, 7}) {
    using var engine = new DnaCalcEngine(seed: seed, processor: DnaCalcProcessor.Amd,
        now: new DateTime(2026,12,24), excelVersion: 2611);
    var sample = engine.Formula("=RANDBETWEEN(1,1000)");
    var book = engine.NewWorkbook();
    book["A1:C1"] = new object[,] {{"Sample seed", "Call", "Formula"}};
    var rows = new object[6,3];
    for (int i = 0; i < 6; i++) {
        rows[i,0] = (double)seed;
        rows[i,1] = engine.RANDBETWEEN(1,1000);
        rows[i,2] = sample.Value ?? throw new InvalidOperationException();
        Console.WriteLine($"{seed} {rows[i,1]} {rows[i,2]}");
    }
    book["A2:C7"] = rows;
    book.Save($"cs-{seed}.xlsx");
}
