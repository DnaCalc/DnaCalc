import { Engine } from "dnacalc";
import fs from "node:fs";

for (const across of [false, true]) {
    const engine = new Engine();
    const book = engine.openWorkbook(fs.readFileSync("pay.xlsx"), "pay.xlsx");
    const range = (cell) => book.application.get("Range", cell);
    range("A1:D4").call("Copy");
    range("A7").call("PasteSpecial", -4104, -4142, false, across);
    book.calculate(true);
    const layout = across ? "across" : "down";
    for (const cell of across ? ["B8", "C8", "D8"] : ["B8", "B9", "B10"]) {
        const red = range(cell).get("DisplayFormat").get("Interior").get("Color") === 255;
        console.log(layout, cell, book.get(cell), red ? "HOLD" : "pay");
    }
    fs.writeFileSync("node-" + layout + ".xlsx", book.save());
    engine.close();
}
