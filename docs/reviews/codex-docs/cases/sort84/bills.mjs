import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const engine = new Engine();
const book = engine.openWorkbook(readFileSync("orders.xlsx"), "orders.xlsx");
const app = book.application;
app.get("Range", "A2:C4").call("Sort", app.get("Range", "B2"), 2);
book.calculate(true);
console.log(book.get("A2:C5"));
writeFileSync("node.xlsx", book.save());
engine.close();
