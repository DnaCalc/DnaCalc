import { Engine } from "dnacalc";
import { writeFileSync } from "node:fs";

const start = new Date("2026-12-24T09:30:00+02:00");
const end = new Date("2026-12-24T08:30:00+00:00");
console.log("Hours in Node", (end - start) / 3600000);
const engine = new Engine({ processor: "amd" });
const book = engine.newWorkbook();
book.set("A1:D1", [["Start", "End", "Hours", "Pay"]]);
book.set("A2", start);
book.set("B2", end);
book.set("A3:B3", [[start, end]]);
for (const row of [2, 3]) {
    book.set("C" + row, `=ROUND(24*(B${row}-A${row}),2)`);
    book.set("D" + row, `=C${row}*150`);
}
console.log("Hours and pay", book.get("C2:D3"));
const data = book.save();
writeFileSync("node.xlsx", data);
engine.close();

const check = new Engine({ processor: "amd" });
const again = check.openWorkbook(data, "node.xlsx");
again.calculate(true);
console.log("Reopened", again.get("A2:D3"));
check.close();
