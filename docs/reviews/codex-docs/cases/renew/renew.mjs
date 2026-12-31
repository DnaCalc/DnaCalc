import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const mode of ["number", "range", "each"]) {
    const path = "js-" + mode + ".xlsx";
    const engine = new Engine();
    const b = engine.newWorkbook().set("D1:D2", [100, 150]);
    const charges = ["B1", "B2", "B3"];
    for (const cell of charges) b.set(cell, "=$D$1");
    b.set("B4", "=SUM(B1:B3)");
    try {
        if (mode === "each") {
            for (const cell of charges) b.set(cell, "=$D$2");
        } else {
            b.set("B1:B3", mode === "number" ? 150 : "=$D$2");
        }
    } catch (error) {
        console.log(mode, error.message);
    }
    writeFileSync(path, b.save());
    engine.close();
    const check = new Engine();
    const copy = check.openWorkbook(readFileSync(path), path).calculate(true);
    console.log(path, copy.get("B1:B4"), charges.map(cell => copy.formula(cell)));
    check.close();
}
