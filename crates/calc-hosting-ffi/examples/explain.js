// One formula, looked into: its value, its steps, what is wrong with it, and help while it is typed. The same as explain.c,
// explain.py and Explain/Program.cs.
import { Formulas } from "../js/formulas.js";

const excel = new Formulas();
const tax = excel.formula("=IF(B1>Limit, (B1-Limit)*Rate, 0)");
tax.set("B1", 520_000);
tax.set("Rates!A1:B2", [["Limit", 370_500], ["Rate", 0.31]]);
tax.name("Limit", "=Rates!$B$1").name("Rate", "=Rates!$B$2");

console.log(tax.text, "is", tax.value, "shown as", tax.shown("#,##0.00"));
for (const step of tax.steps) console.log("  ".repeat(step.depth + 1) + step.text, "=", step.value === undefined ? "not needed" : step.value);
console.log("F9 on B1-Limit:", tax.part("B1-Limit"));
console.log("it read:", tax.reads.join(", "));

tax.text = "=SUM(B1, , (2)";
for (const problem of tax.problems) console.log(`at ${problem.start}: ${problem.message}`);

for (const one of excel.complete("=XLO")) console.log(`${one.label}: ${one.description}`);
const call = excel.callAt("=XLOOKUP(A1, B1:B9, ");
console.log(`${call.signature}, argument ${call.argument + 1}`);
excel.close();
