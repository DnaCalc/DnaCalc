import { Engine } from "dnacalc";
import { writeFileSync } from "node:fs";
const engine = new Engine();
let calls = 0;
function delta(after, before) {
    calls++;
    return after - before;
}
engine.define("DELTA", delta);
engine.define("PRICE_DELTA", (after, before) => after - before);
console.log("Direct", delta(115, 100));
calls = 0;
console.log("Formula", engine.formula("=DELTA(115,100)").value);
const book = engine.newWorkbook();
book.set("A1:B1", [[115, 100]]);
book.set("C1", "=DELTA(A1,B1)").set("D1", "=PRICE_DELTA(A1,B1)").set("E1", "=C1*1000");
console.log("Sheet", book.get("A1:E1"));
writeFileSync("prices-js.xlsx", book.save());
console.log("DELTA calls", calls);
console.log(engine.list().find(row => row.name === "DELTA").description);
engine.close();
