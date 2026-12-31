import { Engine, toSerial } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const year of [2026, 2027]) {
    const at = new Date(year, 11, 24, 9, 30);
    const engine = new Engine({ now: toSerial(at), macros: "guarded" });
    const book = engine.openWorkbook(readFileSync("check.xlsm"), "check.xlsm");
    book.application.call("Run", "Module1.Ring");
    console.log(year, engine.TODAY(), book.get("B4:D4"));
    writeFileSync("js-" + year + ".xlsm", book.save());
    engine.close();
}
