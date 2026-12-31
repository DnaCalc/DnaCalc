import { Engine } from "dnacalc";
import fs from "node:fs";

const engine = new Engine();
engine.define("FLAG_TEXT", paid => String(paid).toUpperCase());
engine.define("BALANCE_FOR", (amount, paid) => paid ? 0 : amount);
const book = engine.openWorkbook(fs.readFileSync("export.xlsx"), "export.xlsx");
book.calculate(true);
console.log(book.get("A1:H5"));
fs.writeFileSync("node.xlsx", book.save());
engine.close();
