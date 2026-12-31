import { Engine } from "dnacalc";
import fs from "node:fs";

for (const seed of [0, 1, 7]) {
    const engine = new Engine({seed, processor: "amd", now: 46380, excelVersion: 2611});
    const sample = engine.formula("=RANDBETWEEN(1,1000)");
    const book = engine.newWorkbook();
    book.set("A1:C1", [["Sample seed", "Call", "Formula"]]);
    const rows = Array.from({length: 6}, () => [seed, engine.RANDBETWEEN(1, 1000), sample.value]);
    book.set("A2:C7", rows);
    console.log(seed, book.get("B2:C7"));
    fs.writeFileSync("js-" + seed + ".xlsx", book.save());
    engine.close();
}
