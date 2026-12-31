import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
for (const name of ["tables","plain"]) {
    const engine = new Engine();
    const path = name + ".xlsx";
    const book = engine.openWorkbook(readFileSync(path),path);
    const app = book.application;
    book.calculate(true);
    console.log(name,book.formula("South!C2"),book.get("South!C5"));
    app.get("ActiveWorkbook").get("Worksheets").call("FillAcrossSheets",app.get("Range","North!C2:C3"),2);
    book.calculate(true);
    console.log(book.formula("South!C2"),book.get("South!C5"),book.get("West!C5"));
    writeFileSync("node-"+path,book.save());
    engine.close();
}
