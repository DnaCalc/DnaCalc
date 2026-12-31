import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

for (const mode of ["close", "keep", "object"]) {
    const engine = new Engine();
    const setup = engine.newWorkbook();
    const first = engine.newWorkbook();
    if (mode !== "keep") setup.close();
    const last = engine.newWorkbook();
    for (const [book, label, units] of [[first, "Paid", 150], [last, "Draft", 300]]) {
        book.set("A1:B1", [[label, units]]).set("C1", "=B1*5");
    }
    const app = last.application;
    const active = app.get("ActiveWorkbook");
    console.log(mode, first.application.get("ActiveWorkbook").get("FullName"), active.get("FullName"));
    const target = mode === "object" ? active : app.get("Workbooks").get("Item", active.get("FullName"));
    const sheet = target.get("Worksheets", 1);
    console.log("selected", sheet.get("Range", "A1").get("Value2"));
    sheet.get("Range", "B1").set("Value2", 350);
    writeFileSync(mode + "-Paid.xlsx", first.save());
    writeFileSync(mode + "-Draft.xlsx", last.save());
    engine.close();
    const again = new Engine();
    for (const label of ["Paid", "Draft"]) {
        const file = mode + "-" + label + ".xlsx";
        console.log(again.openWorkbook(readFileSync(file), file).get("A1:C1"));
    }
    again.close();
}
