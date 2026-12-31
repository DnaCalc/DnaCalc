import { Engine } from "dnacalc";
import fs from "node:fs";

for (const method of ["kept", "again", "reverse"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(fs.readFileSync("order.xlsx"), "order.xlsx");
    const ruleAt = address => book.application.get("Range", address)
        .get("FormatConditions").get("Item", 1);
    const large = ruleAt("B2:B4");
    let low = ruleAt("C2:C4");
    console.log(method, large.get("Formula1"), low.get("Formula1"));
    if (method === "reverse") {
        low.call("Delete");
        large.call("Delete");
    } else {
        large.call("Delete");
        if (method === "again") low = ruleAt("C2:C4");
        low.call("Delete");
    }
    book.calculate(true);
    console.log(book.application.get("Range", "D2")
        .get("DisplayFormat").get("NumberFormat"), book.get("E2"));
    fs.writeFileSync("node-" + method + ".xlsx", book.save());
    engine.close();
}
