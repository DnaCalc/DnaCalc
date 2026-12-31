import fs from "node:fs";
import { Engine } from "dnacalc";

for (const mode of ["down", "row"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(fs.readFileSync("pay.xlsx"), "pay.xlsx");
    const area = book.application.get("Range", "A2:C2");
    if (mode === "down") area.call("Insert", -4121);
    else area.get("EntireRow").call("Insert");
    book.calculate(true);
    console.log(mode, book.get("A3:C5"));
    fs.writeFileSync("node-" + mode + ".xlsx", book.save());
    engine.close();
}
