import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const engine = new Engine();
const book = engine.openWorkbook(readFileSync("review.xlsx"), "review.xlsx");
book.calculate(true);
const shown = book.formula("B2");
console.log(shown, book.get("B2"), book.get("E2"));
for (const step of book.steps("B2"))
    console.log("  ".repeat(step.depth) + step.text, "=", step.value);
book.set("B2", shown);
book.calculate(true);
console.log(book.formula("B2"), book.get("B2"), book.get("E2"));
writeFileSync("node.xlsx", book.save());
engine.close();
