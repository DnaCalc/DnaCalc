import { Engine } from "dnacalc";
const engine = new Engine();
const calls = [];
engine.define("RATE_FOR", (score) => {
    calls.push(score);
    return score >= 700 ? 0.0925 : 0.115;
});
const book = engine.newWorkbook();
book.set("A1", 690);
book.set("B1", "=RATE_FOR(A1)");
console.log("after formula", calls);
for (const score of [698, 699, 701]) book.set("A1", score);
console.log("before first read", calls);
console.log("first read", book.get("B1"), calls);
engine.close();
