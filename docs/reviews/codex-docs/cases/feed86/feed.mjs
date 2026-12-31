import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

for (const name of ["pending", "blank", "error", "known"]) {
    const engine = new Engine();
    const file = name + ".xlsx";
    const book = engine.openWorkbook(readFileSync(file), file);
    book.calculate(true);
    const cells = address => book.application.get("Range", address);
    console.log(name, book.get("Feed!A2:A4"), book.get("Statement!B7"));
    console.log(cells("Feed!A2:A4").call("TextToColumns", cells("Statement!A2"),
                1, 1, false, false, false, false, false, true, "|"));
    book.calculate(true);
    console.log(book.get("Statement!A2:B4"), book.get("Statement!B7"));
    writeFileSync("node-update-" + name + ".xlsx", book.save());
    engine.close();
}
