import { Engine } from "dnacalc";
import fs from "node:fs";

for (const label of ["loan", "direct", "plain"]) {
    const engine = new Engine();
    engine.define("RATE_FOR", (score) => score >= 700 ? 0.0925 : 0.115);
    const file = label + ".xlsx";
    const book = engine.openWorkbook(fs.readFileSync(file), file);
    book.calculate(true);
    console.log(file, book.get("B3:B5"), book.get("D3:G5"));
    fs.writeFileSync("js-" + file, book.save());
    engine.close();
}
