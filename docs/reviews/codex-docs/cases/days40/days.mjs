import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
for (const name of ["missing", "waived", "received"]) {
    const engine = new Engine();
    const b = engine.openWorkbook(readFileSync(name + ".xlsx"), name + ".xlsx");
    const app = b.application;
    const days = app.get("Range", "B2:B4");
    const values = days.get("Value2");
    const fn = app.get("WorksheetFunction");
    console.log(name, values, fn.call("Average", days), fn.call("Average", values), engine.AVERAGE(values));
    app.get("Range", "C2:C4").set("Value2", values);
    b.set("D2:D4", values);
    for (let i = 2; i <= 4; i++)
        app.get("Range", "E"+i).set("Value2", app.get("Range", "B"+i).get("Value2"));
    b.calculate(true);
    console.log(b.get("A2:E7"));
    writeFileSync("js-"+name+".xlsx", b.save());
    engine.close();
}
