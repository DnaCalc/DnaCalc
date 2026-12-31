import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

const engine = new Engine();
const book = engine.openWorkbook(readFileSync("orders.xlsx"), "orders.xlsx");
const cells = address => book.application.get("Range", address);
book.calculate(true);
console.log(book.get("C7"));
cells("A1:C5").call("Subtotal", 1, -4157, [3], true, false, 1);
book.calculate(true);
console.log(book.get("C10"));
cells("A1:C8").call("RemoveSubtotal");
book.calculate(true);
console.log(book.get("C7"));
writeFileSync("node-remove.xlsx", book.save());
engine.close();
