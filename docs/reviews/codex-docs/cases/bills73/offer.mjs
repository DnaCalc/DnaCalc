import { Engine } from "dnacalc";
import fs from "node:fs";

for (const method of ["column", "again", "range"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(fs.readFileSync("bills.xlsx"), "bills.xlsx");
    const columns = book.application.get("ActiveSheet").get("ListObjects")
        .get("Item", "Bills").get("ListColumns");
    let offer = columns.get("Item", "Offer");
    const cells = offer.get("DataBodyRange");
    columns.get("Item", "Estimate").call("Delete");
    if (method === "again") offer = columns.get("Item", "Offer");
    const target = method === "range" ? cells : offer.get("DataBodyRange");
    target.call("ClearContents");
    book.calculate(true);
    console.log(method, offer.get("Name"), book.get("B8"));
    fs.writeFileSync("node-" + method + ".xlsx", book.save());
    engine.close();
}
