import { Formulas } from "dnacalc/formulas";
const excel = new Formulas();
const named = "=IF(B1>Limit, (B1-Limit)*Rate, 0)";
const direct = "=IF(B1>Rates!C$2, (B1-Rates!C$2)*Rates!C$3, 0)";
for (const [col, where] of [[""],["C"],["C","A1"],["$C"]]) {
    const tax = excel.formula(col ? named : direct);
    if (where) tax.place(where);
    tax.set("B1", 520000);
    tax.set("Rates!A1:C3", [["Year",2025,2026],["Limit",370500,450000],["Rate",.31,.20]]);
    if (col) tax.name("Limit","=Rates!"+col+"$2").name("Rate","=Rates!"+col+"$3");
    console.log(col || "Direct",where,tax.value,tax.reads,tax.problems);
}
excel.close();
