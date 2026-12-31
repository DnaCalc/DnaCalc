import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

for (const [region, units] of [["North",100], ["South",200]]) {
    const engine = new Engine();
    const book = engine.newWorkbook();
    book.set("A1:B1", [["Units","Charge"]]).set("A2", units).set("B2", "=A2*10");
    writeFileSync(region + ".xlsx", book.save());
    engine.close();
}
for (const mode of ["activate", "direct"]) {
    const engine = new Engine();
    const [north, south] = ["North", "South"].map(region => {
        const file = resolve(region + ".xlsx");
        return engine.openWorkbook(readFileSync(file), file);
    });
    const app = north.application;
    const target = app.get("Workbooks").get("Item", "South.xlsx");
    console.log(mode, "selected", target.get("Name"));
    if (mode === "activate") {
        target.call("Activate");
        app.get("Range", "A2").set("Value2", 250);
    } else {
        target.get("Worksheets", 1).get("Range", "A2").set("Value2", 250);
    }
    console.log("active", app.get("ActiveWorkbook").get("Name"));
    writeFileSync(mode + "-North.xlsx", north.save());
    writeFileSync(mode + "-South.xlsx", south.save());
    engine.close();
    const again = new Engine();
    for (const region of ["North", "South"]) {
        const file = mode + "-" + region + ".xlsx";
        console.log(region, again.openWorkbook(readFileSync(file), file).get("A2:B2"));
    }
    again.close();
}
