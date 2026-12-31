import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const engine = new Engine();
engine.define("RATE_FOR", (score) => (score >= 700 ? 0.0925 : 0.115));
for (const input of ["empty-score.xlsx", "empty-js.xlsx"]) {
    const book = engine.openWorkbook(readFileSync(input), input);
    console.log(input, book.get("D1:H3").map(row => row.map(String)));
    console.log("Exception", engine.failure("RATE_FOR"));
    if (input === "empty-score.xlsx") writeFileSync("empty-js.xlsx", book.save());
    book.set("D3", "Blue");
    console.log("Known ID", book.get("D3:H3").flat().map(String));
    book.close();
}
engine.close();
