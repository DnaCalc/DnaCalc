import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const shape of ["grow", "ready", "range"]) {
    for (const kind of ["custom", "whole"]) {
        const engine = new Engine();
        const file = shape + "-" + kind + ".xlsx";
        const book = engine.openWorkbook(readFileSync(file), file);
        try {
            book.enter("A5", "6");
        } catch (error) {
            console.log(error.message);
        }
        const rule = book.application.get("Range", "A5").get("Validation");
        console.log(file, rule.get("Value"), book.get("E9"), book.get("E10"));
        writeFileSync("js-" + file, book.save());
        engine.close();
    }
}
