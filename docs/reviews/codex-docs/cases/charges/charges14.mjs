import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
const engine = new Engine();
const book = engine.newWorkbook();
book.set("A1:D1", [["Units", "Value2", "Formula", "Formula2"]]);
book.set("A2:A4", [1, 4, 6]);
for (const [column, prop] of [["B", "Value2"], ["C", "Formula"], ["D", "Formula2"]]) {
    const target = book.application.get("Range", column+"2:"+column+"4");
    target.set(prop, "=$A2*75");
    book.set(column+"5", "=SUM("+column+"2:"+column+"4)");
}
console.log(book.get("A1:D5"));
writeFileSync("js-charges.xlsx", book.save());
engine.close();
const next = new Engine();
const again = next.openWorkbook(readFileSync("js-charges.xlsx"), "js-charges.xlsx");
again.calculate(true);
console.log(again.get("B5:D5"));
console.log(["B4","C4","D4"].map(cell => again.formula(cell)));
next.close();
