import { Engine } from "dnacalc";
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { resolve, dirname, basename } from "node:path";

for (const [month, sales] of [["Jan", 100], ["Feb", 200]]) {
    mkdirSync(month);
    const e = new Engine();
    const book = e.newWorkbook();
    book.set("A1", sales).set("B1", "=A1*10");
    writeFileSync(month + "/Sales.xlsx", book.save());
    e.close();
}
for (const key of ["Name", "FullName"]) {
    const e = new Engine();
    const [jan, feb] = ["Jan", "Feb"].map(month => {
        const file = resolve(month, "Sales.xlsx");
        return e.openWorkbook(readFileSync(file), file);
    });
    const app = feb.application;
    const active = app.get("ActiveWorkbook");
    const target = app.get("Workbooks").get("Item", active.get(key));
    const monthOf = book => basename(dirname(book.get("FullName")));
    console.log(key, "active", monthOf(active), "selected", monthOf(target));
    target.get("Worksheets", 1).get("Range", "A1").set("Value2", 250);
    writeFileSync(key + "-Jan.xlsx", jan.save());
    writeFileSync(key + "-Feb.xlsx", feb.save());
    e.close();
    const fresh = new Engine();
    for (const month of ["Jan", "Feb"]) {
        const file = key + "-" + month + ".xlsx";
        console.log(month, fresh.openWorkbook(readFileSync(file), file).get("A1:B1"));
    }
    fresh.close();
}
