import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
const engine = new Engine();
const b = engine.openWorkbook(readFileSync("fees.xlsx"),"fees.xlsx");
const app = b.application;
const cells = address => app.get("Range", address);
for (const c of "CDEF") cells(c+"2:"+c+"5").call("ClearContents");
const values = cells("B2:B5").get("Value2");
console.log(values);
b.set("C2:C5", values);
cells("D2:D5").set("Value2", values);
cells("E2:E5").set("Value2", values);
cells("B2:B5").call("Copy");
cells("F2:F5").call("PasteSpecial", -4163);
b.calculate(true);
for (const c of "BCDEF") {
    const fees = cells(c+"2:"+c+"5");
    console.log(c, fees.call("SpecialCells", 4).get("Address"), b.get(c+"6"));
}
writeFileSync("copy.xlsx", b.save());
engine.close();
