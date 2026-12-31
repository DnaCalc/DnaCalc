import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const name of ["amount", "units"]) {
    for (const entries of [["5"], ["5", "2"], ["5", "-2"]]) {
        const engine = new Engine();
        const file = name + ".xlsx";
        const book = engine.openWorkbook(readFileSync(file), file);
        entries.forEach((value, index) => book.enter("A" + (5 + index), value));
        const out = "js-" + name + "-" + entries.join("_") + ".xlsx";
        console.log(out, book.get("E7:E9"));
        writeFileSync(out, book.save());
        engine.close();
    }
}
