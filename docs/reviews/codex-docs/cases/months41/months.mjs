import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const route of ["close", "keep", "direct", "retry"]) {
    const engine = new Engine();
    const jan = engine.openWorkbook(readFileSync("Jan.xlsx"), "Jan.xlsx");
    const feb = engine.openWorkbook(readFileSync("Feb.xlsx"), "Feb.xlsx");
    const app = jan.application;
    const target = app.get("Workbooks").get("Item", "Feb.xlsx");
    const sheet = target.get("Worksheets", 1);
    let paid = sheet.get("Range", "B2");
    if (target.get("Name") !== "Feb.xlsx" || sheet.get("Range", "A1").get("Value2") !== "Feb" ||
        paid.get("Value2") !== 150) throw Error("Wrong initial payment");
    if (route === "direct") paid = feb.application.get("Range", "B2");
    if (route !== "keep") jan.close();
    try {
        paid.set("Value2", 350);
        console.log(route, "updated");
    } catch (error) {
        console.log(route, error.message);
        if (route === "retry") feb.application.get("Range", "B2").set("Value2", 350);
    }
    console.log("February open", feb.get("A1:B3"));
    writeFileSync("js-" + route + ".xlsx", feb.save());
    engine.close();
}
