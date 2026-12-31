import {Engine} from "dnacalc";
import {readFileSync} from "node:fs";

for (const name of ["whole","tenths","hundredths","normal"]) {
    const engine = new Engine();
    const file = name+".xlsx";
    const book = engine.openWorkbook(readFileSync(file), file);
    book.calculate(true);
    console.log(name, book.get("B3:B5").flat());
    for (const cell of ["B3","B4","B5"])
        for (const step of book.steps(cell))
            console.log("  ".repeat(step.depth) + step.text, "=", +step.value.toFixed(4));
    engine.close();
}
