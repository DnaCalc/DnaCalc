import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const mode of ["active", "explicit"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("prices.xlsx"), "prices.xlsx");
    const app = book.application;
    console.log("Reopened", app.get("ActiveSheet").get("Name"), app.get("ActiveSheet").get("Visible"));
    if (mode === "explicit")
        app.get("ActiveWorkbook").get("Worksheets").get("Item", "Approved").call("Activate");
    app.get("ActiveSheet").get("Range", "B2").set("Value2", 175);
    console.log(mode, book.get("Estimate!B2"), book.get("Approved!B2"));
    writeFileSync("js-" + mode + ".xlsx", book.save());
    engine.close();
}
