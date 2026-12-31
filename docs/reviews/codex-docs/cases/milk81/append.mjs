import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
for (const source of ["orders", "lookup"]) {
    for (const mode of ["direct", "repeat", "property", "add"]) {
        const e = new Engine();
        const file = source + ".xlsx";
        const b = e.openWorkbook(readFileSync(file), file);
        const c = b.application.get("Range", "C3");
        const table = b.application.get("ActiveSheet").get("ListObjects").get("Item", "Orders");
        if (mode === "property") c.set("Formula", c.get("Formula"));
        if (mode === "repeat" || mode === "add") b.enter("C3", b.formula("C3"));
        if (mode === "add") {
            try { table.get("ListRows").call("Add"); }
            catch (err) {
                console.log(source, mode, err.message);
                e.close();
                continue;
            }
        }
        b.enter("A5", "Milk").enter("B5", "4").calculate(true);
        console.log(source, mode, b.formula("C3"), table.get("Range").get("Address"), b.get("C5"), b.get("F7:F8"));
        writeFileSync(source + "-js-" + mode + ".xlsx", b.save());
        e.close();
    }
}
