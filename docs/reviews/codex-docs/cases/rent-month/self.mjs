import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
for (const absolute of [false, true]) {
    const engine = new Engine();
    const name = absolute ? resolve("Jan.xlsx") : "Jan.xlsx";
    const book = engine.openWorkbook(readFileSync(name), name);
    console.log(absolute ? "absolute" : "relative", book.get("D2"), book.get("E2"));
    book.calculate(true);
    console.log("after full calculation", book.get("D2"), book.get("E2"));
    writeFileSync(absolute ? "Jan-abs-node.xlsx" : "Jan-rel-node.xlsx", book.save());
    engine.close();
}
