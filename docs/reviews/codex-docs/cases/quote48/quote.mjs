import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const trial of ["number", "formula", "range", "input"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("loan.xlsx"), "loan.xlsx");
    const target = trial === "input" ? "B1" : "B4";
    const cell = book.application.get("Range", target);
    console.log(trial, target, cell.get("Locked"));
    try {
        if (trial === "range") cell.set("Formula", "=250000+25000");
        else if (trial === "number") book.set(target, 275000);
        else book.set(target, "=250000+25000");
    } catch (why) {
        console.log(why.message);
    }
    book.calculate(true);
    console.log(book.get("B1"), book.formula("B4"), book.get("B4"), book.get("B5"));
    writeFileSync("js-" + trial + ".xlsx", book.save());
    engine.close();
}
