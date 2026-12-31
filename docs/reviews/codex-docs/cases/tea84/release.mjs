import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const method of ["kept", "again", "before", "sort"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("dispatch.xlsx"), "dispatch.xlsx");
    const app = book.application;
    const range = address => app.get("Range", address);
    let tea = range("A3").get("Comment");
    console.log(method, tea.get("Parent").get("Address"), tea.call("Text"));
    if (method === "before") tea.call("Text", "PAID - send");
    range("A2:C4").call("Sort", range("B2"), 2);
    if (method === "again") {
        if (book.get("A2") !== "Tea") throw Error("Unexpected order");
        tea = range("A2").get("Comment");
    }
    if (method === "kept" || method === "again") {
        console.log("after sort", tea.get("Parent").get("Address"), tea.call("Text"));
        tea.call("Text", "PAID - send");
    }
    book.calculate(true);
    writeFileSync("node-" + method + ".xlsx", book.save());
    engine.close();
}
