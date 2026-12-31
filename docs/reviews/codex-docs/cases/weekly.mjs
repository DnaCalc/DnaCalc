import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const engine = new Engine();
const b = engine.newWorkbook().set("B1:B3", [100, 200, 300]).set("X1", 75);
const formulas = ["=LET(x,B1,y,B3,SUM(x:y))",
                  "=LET(x,B1,y,B3,SUM((x):(y)))",
                  "=LET(first,B1,last,B3,SUM(first:last))"];
for (const [i, text] of formulas.entries()) {
    const f = engine.formula(text).set("B1:B3", b.get("B1:B3")).set("X1", b.get("X1"));
    const cell = "D" + (i + 1);
    b.set(cell, text);
    console.log(text, f.problems, f.reads, f.value, b.get(cell));
    console.log("Other expense changed, preview", f.set("X1", 85).value);
}
b.set("X1", 85);
writeFileSync("weekly-js.xlsx", b.save());
engine.close();
const check = new Engine();
const book = check.openWorkbook(readFileSync("weekly-js.xlsx"), "weekly-js.xlsx");
console.log("Reopened", book.calculate(true).get("D1:D3"));
check.close();
