using System;
using DnaCalc;

foreach (var mode in new[] {"number","range","each"}) {
    var path = "cs-" + mode + ".xlsx";
    var cells = new[] {"B1", "B2", "B3"};
    using (var engine = new DnaCalcEngine()) {
        var b = engine.NewWorkbook();
        b["D1:D2"] = new[] {100.0,150.0};
        foreach (var address in cells) b[address] = "=$D$1";
        b["B4"] = "=SUM(B1:B3)";
        try {
            if (mode == "each") {
                foreach (var address in cells) b[address] = "=$D$2";
            } else {
                b["B1:B3"] = mode == "number" ? 150 : "=$D$2";
            }
        } catch (DnaCalcException error) { Console.WriteLine($"{mode} {error.Message}"); }
        b.Save(path);
    }
    using var check = new DnaCalcEngine();
    var again = check.OpenWorkbook(path);
    again.Calculate(true);
    Console.WriteLine($"{path} {again["B1"]} {again["B2"]} {again["B3"]} total {again["B4"]}");
}
