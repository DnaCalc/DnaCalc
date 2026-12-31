import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const mode of ["manual", "calculate", "auto"]) {
    const engine = new Engine();
    const file = (mode === "auto" ? mode : "manual") + ".xlsx";
    const book = engine.openWorkbook(readFileSync(file), file);
    book.set("B6", 100000).set("B3", 0.115);
    if (mode === "calculate") book.calculate();
    console.log(mode, "Payment", book.get("B4"));
    for (const cell of ["B1", "B4"])
        for (const step of book.steps(cell))
            console.log(cell, step.text, step.value);
    book.set("B7", Number(book.steps("B4").at(-1).value.toFixed(2)));
    writeFileSync("node-" + mode + ".xlsx", book.save());
    console.log("Saved", book.get("B4"), book.get("B7"), book.get("B8"));
    engine.close();
}
