import { Engine } from "dnacalc";
import fs from "node:fs";

for (const mode of ["spill", "separate", "index"]) {
    const engine = new Engine();
    const file = mode + ".xlsx";
    const book = engine.openWorkbook(fs.readFileSync(file), file);
    book.calculate(true);
    const app = book.application;
    const cell = address => app.get("Range", address);
    const price = cell("B2");
    console.log(mode, "before", price.get("Dependents").get("Address"), book.get("F6:F7"));
    book.set("B2", 250).calculate(true);
    const affected = price.get("Dependents");
    console.log("after", affected.get("Address"), "sources for South", cell("F7").get("Precedents").get("Address"));
    for (const i of [6, 7]) {
        if (app.call("Intersect", affected, cell("F" + i)) != null)
            book.set("B" + i, book.get("F" + i));
    }
    console.log("bills", book.get("B6:B7"), "totals", book.get("F6:F7"));
    fs.writeFileSync(mode + "-node.xlsx", book.save());
    engine.close();
}
