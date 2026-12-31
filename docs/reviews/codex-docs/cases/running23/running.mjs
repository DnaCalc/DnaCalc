import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const engine = new Engine();
const total = engine.formula("=SUM(A1:A3)*B1").set("A1:A3", [1, 2, 3]).set("B1", 10);
console.log(total.value, total.reads.join());
console.log("Default cell", engine.formula("=ADDRESS(ROW(),COLUMN())").value);
const book = engine.newWorkbook();
book.set("A1:E1", [["Day", "Received", "To date", "Preview", "Placed"]]);
book.set("A2:A4", [1, 2, 3]).set("B2:B4", [100, 200, 300]);
const text = "=SUM(TAKE(B$2:B$4,ROW()-1))";
for (const row of [2, 3, 4]) {
    const cell = "C" + row;
    const preview = engine.formula(text).set("B2:B4", [100, 200, 300]);
    console.log(cell, preview.problems, preview.reads);
    book.set("D" + row, preview.value);
    preview.place(cell);
    book.set("E" + row, preview.value);
    book.set(cell, text);
}
console.log(book.get("A1:E4"));
writeFileSync("node.xlsx", book.save());
engine.close();

const check = new Engine();
const saved = check.openWorkbook(readFileSync("node.xlsx"), "node.xlsx");
saved.calculate(true);
console.log(saved.get("C2:E4"));
check.close();
