import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const name of ["stop", "warning", "information"]) {
    const engine = new Engine();
    const file = name + ".xlsx";
    const book = engine.openWorkbook(readFileSync(file), file);
    try {
        book.enter("B2", "10");
    } catch (error) {
        console.log(error.message);
    }
    const rule = book.application.get("Range", "B2").get("Validation");
    console.log(name, rule.get("ShowError"), rule.get("Value"), book.get("D5"));
    writeFileSync("js-" + file, book.save());
    engine.close();
}
