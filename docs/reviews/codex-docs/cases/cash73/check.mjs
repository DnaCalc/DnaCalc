import { Engine } from "dnacalc";
import fs from "node:fs";

for (const test of ["shares", "prefix", "error", "fixed"]) {
    const engine = new Engine();
    const name = test + ".xlsx";
    const book = engine.openWorkbook(fs.readFileSync(name), name);
    book.set("C3", 200);
    book.calculate(true);
    for (const cell of ["D2", "D3", "D4"]) {
        const format = book.application.get("Range", cell).get("DisplayFormat");
        console.log(test, cell, book.get(cell), format.get("NumberFormat"));
    }
    fs.writeFileSync("node-" + name, book.save());
    engine.close();
}
