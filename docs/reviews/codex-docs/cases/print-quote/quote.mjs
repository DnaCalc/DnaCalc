import { Engine, toDate } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const name of ["book.xlsx", "fixed.xlsx"]) {
    const e = new Engine();
    const b = e.openWorkbook(readFileSync(name), name);
    b.calculate(true);
    console.log(name, toDate(b.get("B4")).toString(), b.get("B5:B7"));
    writeFileSync("node-" + name, b.save());
    e.close();
}
