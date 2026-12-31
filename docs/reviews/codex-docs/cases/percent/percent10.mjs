import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const [entry, filename] of [["12", "node-bare.xlsx"], ["12%", "node-sign.xlsx"]]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("percent.xlsx"), "percent.xlsx");
    book.enter("B3", entry);
    console.log(entry, book.get("B3"), book.get("B4").toFixed(2));
    writeFileSync(filename, book.save());
    engine.close();
}
