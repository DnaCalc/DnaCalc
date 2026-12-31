import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const method of ["set", "enter", "amount"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("loan.xlsx"), "loan.xlsx");
    const sheet = book.application.get("ActiveSheet");
    console.log(method, sheet.get("ProtectContents"), sheet.get("Range", "B4").get("Locked"));
    try {
        if (method === "set") book.set("B4", 275000);
        else book.enter(method === "amount" ? "B1" : "B4", "275000");
    } catch (error) {
        console.log(error.message);
    }
    const path = "js-" + method + ".xlsx";
    writeFileSync(path, book.save());
    book.close();
    engine.close();
    const verify = new Engine();
    const saved = verify.openWorkbook(readFileSync(path), path);
    console.log(saved.calculate(true).get("B1:B5").flat());
    verify.close();
}
