import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const locale of ["de-DE","en-US"]) {
    const engine = new Engine({ locale });
    engine.define("RATE_FOR", (score) => (score >= 700 ? 0.0925 : 0.115));
    const path = "py-" + locale + ".xlsx";
    const book = engine.openWorkbook(readFileSync(path), path);
    book.calculate(true);
    console.log(locale, book.get("A2:H4").map(r => r.map(String)));
    writeFileSync("js-" + locale + ".xlsx", book.save());
    engine.close();
}
