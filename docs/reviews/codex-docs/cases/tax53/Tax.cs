using System;
using DnaCalc;
using DnaCalcFormulas excel = new();
string named = "=IF(B1>Limit, (B1-Limit)*Rate, 0)";
string direct = "=IF(B1>Rates!C$2, (B1-Rates!C$2)*Rates!C$3, 0)";
foreach (var (col, where) in new[] { ("",""), ("C",""), ("C","A1"), ("$C","") }) {
    var tax = excel.Formula(col == "" ? direct : named);
    if (where != "") tax.Place(where);
    tax["B1"] = 520000.0;
    tax["Rates!A1:C3"] = new object[,] {
        {"Year",2025.0,2026.0},{"Limit",370500.0,450000.0},{"Rate",0.31,0.20}
    };
    if (col != "") {
        tax.Name("Limit","=Rates!"+col+"$2");
        tax.Name("Rate","=Rates!"+col+"$3");
    }
    Console.WriteLine($"{col} {where} {tax.Value} {string.Join(", ",tax.Reads)}");
    foreach (var problem in tax.Problems) Console.WriteLine(problem.Message);
}
