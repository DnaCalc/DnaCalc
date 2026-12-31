import { Engine } from "dnacalc";
import fs from "node:fs";

for (const layout of ["linked", "local"]) {
    const engine = new Engine();
    const path = layout + ".xlsx";
    const book = engine.openWorkbook(fs.readFileSync(path), path);
    const app = book.application;
    app.get("ActiveWorkbook").get("Worksheets").get("Item", "Rates").call("Activate");
    const cell = address => app.get("Range", address);
    book.calculate(true);
    console.log(layout, app.get("ActiveSheet").get("Name"), book.get("Rates!C2:D2"), book.get("Rates!D4"));
    book.set("Rates!B2", 250).calculate(true);
    console.log(book.get("Rates!C2:D2"), book.get("Rates!D4"));
    console.log("Direct", cell("B2").get("DirectDependents").get("Address"));
    console.log("All", cell("B2").get("Dependents").get("Address"));
    console.log("Total uses", cell("D4").get("Precedents").get("Address"));
    fs.writeFileSync(layout + "-node.xlsx", book.save());
    engine.close();
}
