import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

function start() {
    const engine = new Engine();
    engine.define("FIRST.GROSS", (price, rate) => price * (1 + (rate ?? 0.15)));
    return engine;
}
const engine = start();
const book = engine.newWorkbook();
book.set("A1:F5", [
    ["From", "Net", "Rate", "Gross", "With VALUE", "Sheet"],
    ["Import", 100, "0", null, null, null],
    ["Import", 100, "0.15", null, null, null],
    ["Number", 100, 0, null, null, null],
    ["Number", 100, 0.15, null, null, null]
]);
for (let i = 2; i <= 5; i++) {
    book.set("D"+i, "=FIRST.GROSS(B"+i+",C"+i+")");
    book.set("E"+i, "=FIRST.GROSS(B"+i+",VALUE(C"+i+"))");
    book.set("F"+i, "=B"+i+"*(1+C"+i+")");
}
book.set("A6","Import total").set("A7","Guide");
for (const col of "DEF") book.set(col+"6", "=SUM("+col+"2:"+col+"3)");
book.set("D7","=FIRST.GROSS(100)");
const range = (a) => book.application.get("Range",a);
range("A1:F7").set("ColumnWidth",12);
range("D2:F7").set("NumberFormat","#,##0.00");
console.table(book.get("A1:F7"));
console.log("Failure", engine.failure("FIRST.GROSS"));
writeFileSync("rates.xlsx", book.save());
engine.close();

const next = start();
const again = next.openWorkbook(readFileSync("rates.xlsx"), "rates.xlsx");
again.calculate(true);
console.table(again.get("A1:F7"));
writeFileSync("again.xlsx", again.save());
const invoice = next.newWorkbook();
invoice.set("A1:F7", again.get("A1:F7"));
const cells = (a) => invoice.application.get("Range",a);
cells("A1:F7").set("ColumnWidth",12);
cells("D2:F7").set("NumberFormat","#,##0.00");
cells("A1:F1").get("Font").set("Bold", true);
cells("A6:F6").get("Font").set("Bold", true);
writeFileSync("invoice.xlsx", invoice.save());
next.close();
