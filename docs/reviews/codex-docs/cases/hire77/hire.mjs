import { Engine } from "dnacalc";
import fs from "node:fs";

const engine = new Engine();
const book = engine.openWorkbook(fs.readFileSync("hire.xlsx"), "hire.xlsx");
const sheet = book.application.get("ActiveSheet");
const morning = sheet.get("Scenarios", "Morning");
console.log(book.get("B3"), book.get("B7"), morning.get("Values"));
morning.call("Show");
book.calculate(true);
console.log(book.get("B3"), book.get("B4"), book.get("B7"), book.get("B8"));
fs.writeFileSync("node.xlsx", book.save());
engine.close();
