import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const method of ["held", "again", "range"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("jobs.xlsx"), "jobs.xlsx");
    const app = book.application;
    const names = app.get("ActiveWorkbook").get("Names");
    let hours = names.get("Item", "HoursWorked");
    const cells = hours.get("RefersToRange");
    names.get("Item", "LastWeek").call("Delete");
    app.get("Range", "A1").get("EntireRow").call("Insert");
    book.set("A1", "Friday");
    if (method === "again") hours = names.get("Item", "HoursWorked");
    const target = method === "range" ? cells : hours.get("RefersToRange");
    target.set("Value2", 8);
    book.calculate(true);
    console.log(method, hours.get("Name"), book.get("D6"), book.get("D8"));
    writeFileSync("node-" + method + ".xlsx", book.save());
    engine.close();
}
