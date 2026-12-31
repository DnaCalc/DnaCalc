import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
for (const mode of ["daily", "lines", "amounts", "north", "hidden"]) {
    const engine = new Engine();
    const orders = engine.openWorkbook(readFileSync(mode + "/Orders.xlsx"), "Orders.xlsx");
    orders.calculate(true);
    const invoice = engine.newWorkbook();
    invoice.set("A1:A6", ["Invoice", "Subtotal 109", "Subtotal 9", "Aggregate", "Source total", "Difference"]);
    invoice.set("B2", "=SUBTOTAL(109,'[Orders.xlsx]Sheet1'!B2:B7)");
    invoice.set("B3", "=SUBTOTAL(9,'[Orders.xlsx]Sheet1'!B2:B7)");
    invoice.set("B4", "=AGGREGATE(9,1,'[Orders.xlsx]Sheet1'!B2:B7)");
    invoice.set("B5", "='[Orders.xlsx]Sheet1'!B9");
    invoice.set("B6", "=B2-B5");
    invoice.application.get("Range", "A1:B6").set("ColumnWidth", 18);
    invoice.application.get("Range", "A2:B2").get("Font").set("Bold", true);
    invoice.calculate(true);
    console.log(mode, orders.get("Sheet1!B9"), orders.get("Check!A1"), invoice.get("B2:B6"));
    writeFileSync(mode + "/node.xlsx", invoice.save());
    engine.close();
}
