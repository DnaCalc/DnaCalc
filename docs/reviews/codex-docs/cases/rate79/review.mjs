import { Engine } from "dnacalc";
import fs from "node:fs";

for (const file of ["direct.xlsx", "fallback.xlsx", "cell.xlsx", "plain.xlsx"]) {
    const engine = new Engine();
    engine.define("RATE_FOR", score => score >= 700 ? 0.0925 : 0.115);
    const book = engine.openWorkbook(fs.readFileSync(file), file);
    book.calculate(true);
    const decisions = ["Decision"];
    for (const cell of ["B2", "B3", "B4"]) {
        const format = book.application.get("Range", cell).get("DisplayFormat");
        decisions.push(format.get("Interior").get("Color") === 255 ? "HOLD" : "SEND");
    }
    console.log(file, book.get("F2:F4"), decisions);
    book.set("G1:G4", decisions);
    fs.writeFileSync("js-" + file, book.save());
    engine.close();
}
