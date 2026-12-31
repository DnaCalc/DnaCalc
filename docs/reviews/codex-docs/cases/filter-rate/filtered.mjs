import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const file of ["filtered.xlsx", "js-filtered.xlsx"]) {
    const engine = new Engine();
    engine.define("RATE_FOR", (score) => (score >= 700 ? 0.0925 : 0.115));
    const book = engine.openWorkbook(readFileSync(file), file);
    book.calculate(true);
    console.log(file, book.get("D2:I4"));
    if (file === "filtered.xlsx") writeFileSync("js-filtered.xlsx", book.save());
    engine.close();
}
