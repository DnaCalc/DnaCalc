import { Engine } from "dnacalc";
import { readFileSync,writeFileSync } from "node:fs";
const engine = new Engine();
const book = engine.openWorkbook(readFileSync("batch.xlsx"),"batch.xlsx");
const quotes = book.get("A2:A1001").map(([amount]) =>
    [Number(engine.PMT(0,4,-amount).toFixed(2))]);
book.set("B2:B1001",quotes);
console.log(book.get("D1002"));
for (const [quote,due] of book.get("B2:C1001")) {
    if (quote !== due) throw new Error("Payment differs");
}
writeFileSync("node-batch.xlsx",book.save());
engine.close();
