import { readFileSync } from "node:fs";
import { Engine } from "dnacalc";

const engine = new Engine();
const calls = [];
engine.define("RATE_FOR", score => {
    calls.push(score);
    return score >= 700 ? 0.0925 : 0.115;
});
const book = engine.openWorkbook(readFileSync("loan.xlsx"), "loan.xlsx");
for (const score of [640, 712]) {
    book.set("B3", score).set("D1", "=RATE_FOR(B3)").set("D2", "=PMT(D1/12,B2,-B1)");
    console.log(score, book.get("B4:B5"), book.get("D1:D2"));
    for (const cell of ["B4", "B5", "D1", "D2"]) {
        const before = calls.length;
        try {
            console.log(cell, book.steps(cell).map(s => [s.text, s.value]));
        } catch (why) {
            console.log(cell, why.message);
        }
        console.log("Extra calls", calls.length - before);
    }
    const preview = engine.formula(book.formula("B4")).set("B1:B3", book.get("B1:B3"));
    const before = calls.length;
    console.log("Standalone", preview.steps.map(s => [s.text, s.value]));
    console.log("Extra calls", calls.length - before);
}
engine.close();
