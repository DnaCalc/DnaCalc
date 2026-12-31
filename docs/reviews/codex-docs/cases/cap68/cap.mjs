import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const mode of ["copy", "cell"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("base.xlsx"), "base.xlsx");
    const rule = book.application.get("Range", "E2").get("Validation");
    rule.call("Add", 1, 1, 8, mode === "copy" ? book.formula("E3") : "=E3");
    rule.set("ShowError", true);
    try {
        book.enter("E2", "10");
    } catch (error) {
        console.log(error.message);
    }
    console.log(mode, rule.get("Formula1"), rule.get("Value"), book.get("E2:E7"));
    writeFileSync("js-" + mode + ".xlsx", book.save());
    engine.close();
}
