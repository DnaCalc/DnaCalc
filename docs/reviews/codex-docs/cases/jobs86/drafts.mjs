import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

for (const name of ["text", "quoted", "general"]) {
    const engine = new Engine();
    const file = name + ".xlsx";
    const book = engine.openWorkbook(readFileSync(file), file);
    book.calculate(true);
    const cells = address => book.application.get("Range", address);
    console.log(name, book.get("B2:B5"), cells("B3").get("PrefixCharacter"));
    console.log(cells("B3:B4").call("Replace", "125", "150", 2, 1, false));
    book.calculate(true);
    console.log(book.get("B2:B5"), cells("B3").get("NumberFormat"), cells("B3").get("HasFormula"));
    writeFileSync("node-replace-" + name + ".xlsx", book.save());
    engine.close();
}
