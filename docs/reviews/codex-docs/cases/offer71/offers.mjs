import { Engine } from "dnacalc";
import fs from "node:fs";

for (const route of ["held", "index", "refresh"]) {
    const path = route + "-node.xlsx";
    const engine = new Engine();
    const book = engine.openWorkbook(fs.readFileSync("offers.xlsx"), "offers.xlsx");
    const sheet = book.application.get("ActiveSheet");
    let old = sheet.get("Scenarios", route === "index" ? 2 : "Approved");
    const draft = sheet.get("Scenarios", "Draft");
    console.log(route, old.get("Name"), old.get("Values"), draft.get("Name"), draft.get("Values"));
    old.set("Name", "Previous");
    draft.set("Name", "Approved");
    if (route === "refresh") old = sheet.get("Scenarios", "Previous");
    console.log("Delete", old.call("Delete"));
    fs.writeFileSync(path, book.save());
    engine.close();

    const reader = new Engine();
    const saved = reader.openWorkbook(fs.readFileSync(path), path);
    const tab = saved.application.get("ActiveSheet");
    console.log("Count", tab.get("Scenarios").get("Count"));
    const left = tab.get("Scenarios", 1);
    left.call("Show");
    saved.calculate(true);
    console.log("Left", left.get("Name"), saved.get("B3"), saved.get("B4").toFixed(2));
    fs.writeFileSync(route + "-node-shown.xlsx", saved.save());
    reader.close();
}
