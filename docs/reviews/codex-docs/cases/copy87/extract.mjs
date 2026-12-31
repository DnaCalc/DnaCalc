import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";

for (const name of ["above", "beside", "twice", "headers", "empty"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("orders.xlsx"), "orders.xlsx");
    const range = key => book.application.get("Range", key);
    function take(test, target) {
        book.calculate(true);
        const result = range("A9:C13").call("AdvancedFilter", 2, range(test), range(target), false);
        book.calculate(true);
        console.log(name, result, book.get("E10:E13"), book.get("F1:H3"));
    }
    if (name === "twice" || name === "headers") take("D1:D2", "F1");
    if (name === "empty") book.set("D5", "South");
    take("D4:D5", {above:"A1", empty:"A1", headers:"F1:H1"}[name] || "F1");
    writeFileSync("node-" + name + ".xlsx", book.save());
    engine.close();
}
