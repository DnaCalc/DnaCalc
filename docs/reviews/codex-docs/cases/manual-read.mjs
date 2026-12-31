import { readFileSync } from "node:fs";
import { Engine } from "dnacalc";
for (const name of ["auto.xlsx", "manual.xlsx"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync(name), name);
    console.log(name, book.get("B4").toFixed(2));
    book.set("B3", 0.115);
    console.log("after edit", book.get("B3"), book.get("B4").toFixed(2), book.why("B4"));
    book.calculate();
    console.log("after calculate", book.get("B4").toFixed(2));
    engine.close();
}
