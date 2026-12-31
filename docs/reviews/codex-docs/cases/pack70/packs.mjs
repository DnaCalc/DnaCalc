import { Engine } from "dnacalc";
import fs from "node:fs";

const engine = new Engine();
const price = units => (units % 1 || units < 1 || units > 6) ? "Hold" : units * 75;
engine.define("PACK_FOR", price);
engine.define("CHECK_FOR", price);
engine.define("UNITS_SEEN", units => units);
const book = engine.openWorkbook(fs.readFileSync("orders.xlsx"), "orders.xlsx");
book.calculate(true);
console.log(book.get("A1:F6"));
fs.writeFileSync("node.xlsx", book.save());
engine.close();
