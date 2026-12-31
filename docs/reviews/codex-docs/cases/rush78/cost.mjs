import { Engine } from "dnacalc";
import fs from "node:fs";

for (const how of ["insert", "cut", "row"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(fs.readFileSync("loads.xlsx"), "loads.xlsx");
    const cells = a => book.application.get("Range", a);
    if (how === "insert") cells("A2:C2").call("Insert", -4121);
    if (how === "cut") cells("A3:C3").call("Cut", cells("A7"));
    if (how === "row") cells("A2").get("EntireRow").call("Insert");
    book.calculate(true);
    console.log(how, cells("E5").get("Formula2"), book.get("D3:F7"));
    fs.writeFileSync("js-" + how + ".xlsx", book.save());
    engine.close();
}
