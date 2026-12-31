import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const name of ["order","higher","pending"]) {
    const e = new Engine();
    const b = e.openWorkbook(readFileSync(name+".xlsx"), name+".xlsx");
    b.calculate(true);
    const prices = e.XLOOKUP(b.get("C2:C4"), b.get("A2:A3"), b.get("B2:B3"), b.get("E2"));
    console.log(name, String(e.SUMPRODUCT(b.get("D2:D4"), prices)), b.get("B6:B10").map(String));
    try { console.log(b.steps("B6").at(-1).value); }
    catch (ex) { console.log("steps refused", ex.message); }
    writeFileSync("js-"+name+".xlsx", b.save());
    e.close();
}
