import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

for (const name of ["record", "scale", "clean"]) {
    const engine = new Engine();
    const file = name + ".xlsx";
    const book = engine.openWorkbook(readFileSync(file), file);
    const cells = key => book.application.get("Range", key);
    book.calculate(true);
    cells("A1:B4").call("AdvancedFilter", 2, cells("D1:D2"), cells("G1"), false);
    book.calculate(true);
    console.log(name, book.get("H2"), cells("H2").get("NumberFormat"), cells("H2").get("Text"));
    writeFileSync("node-" + file, book.save());
    engine.close();
}
