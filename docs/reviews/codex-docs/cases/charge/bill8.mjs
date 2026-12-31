import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const file of ["Text.xlsx", "General.xlsx"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync(file), file);
    console.log(file, book.application.get("Range", "C3").get("NumberFormat"));
    book.set("C3", "=A3*B3");
    console.log("After assignment", book.get("C3:C4"));
    writeFileSync("node-" + file, book.save());
    engine.close();

    const check = new Engine();
    const copy = check.openWorkbook(readFileSync("node-" + file), "node-" + file);
    copy.calculate(true);
    console.log("Reopened", copy.get("C3:C4"));
    copy.application.get("Range", "C3").set("NumberFormat", "General");
    console.log("Changed format", copy.get("C3:C4"));
    copy.set("C3", "=A3*B3");
    console.log("Assigned again", copy.get("C3:C4"));
    check.close();
}
