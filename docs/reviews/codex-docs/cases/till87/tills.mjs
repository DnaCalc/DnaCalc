import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

for (const name of ["New", "Fixed", "Different", "Plain"]) {
    const engine = new Engine();
    const file = name + ".xlsx";
    const book = engine.openWorkbook(readFileSync(file), file);
    book.calculate(true);
    book.application.get("Range", "A1:D5").call("Subtotal",1,-4157,[2,3],true,false,1);
    book.calculate(true);
    console.log(name, book.get("A1:D8"));
    writeFileSync("node-" + file, book.save());
    engine.close();
}
