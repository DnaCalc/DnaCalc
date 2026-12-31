import { Engine } from "dnacalc";
const engine = new Engine();
const book = engine.newWorkbook();
book.set("A1:B3", [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]);
book.set("B4", "=PMT(B3/12,B2,-B1)");
engine.define("RATE_FOR", (score) => (score >= 700 ? 0.0925 : 0.115));
book.set("B3", "=RATE_FOR(712)");
console.log(book.get("B3"), book.get("B4").toFixed(2), engine.failure("RATE_FOR"));
engine.close();
