import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const engine = new Engine();
const book = engine.newWorkbook();
book.set("A1:B2", [["0012", 85], ["12", 260]]);
const app = book.application;
const values = app.get("Range", "A1:B2").get("Value2");
console.log("Read", values);
app.get("Range", "D1:E2").set("Value2", values);
book.set("G1:H2", values);
for (const [code, price] of [["A", "B"], ["D", "E"], ["G", "H"]]) {
    book.set(code + "3", `=XLOOKUP(${code}2,${code}1:${code}2,${price}1:${price}2)`);
    console.log(code, book.get(code + "1:" + price + "3"));
}
writeFileSync("js-codes.xlsx", book.save());
engine.close();

const check = new Engine();
const again = check.openWorkbook(readFileSync("js-codes.xlsx"), "js-codes.xlsx");
again.calculate(true);
console.log("Reopened", again.get("A1:H3"));
check.close();
