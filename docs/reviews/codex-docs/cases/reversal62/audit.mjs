import { Engine } from "dnacalc";
import { SUMIF, AVERAGEIF } from "dnacalc/functions";
import fs from "node:fs";

for (const file of ["returned", "partial", "kept"]) {
    const engine = new Engine();
    const data = fs.readFileSync(file+".xlsx");
    const book = engine.openWorkbook(data, file+".xlsx");
    book.calculate(true);
    for (let row=3; row<=6; row++) {
        const steps = book.steps("D"+row);
        const args = steps.filter(s => s.depth === 1);
        const func = row < 5 ? SUMIF : AVERAGEIF;
        const result = func(...args.map(s => s.value));
        console.log(file, row, ...steps.map(s => s.value), "From steps", result);
        book.set("E"+row, result);
    }
    console.log("Due", book.get("D8:F8"));
    fs.writeFileSync("node-"+file+".xlsx", book.save());
    engine.close();
}
