import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
for (const row of [false, true]) {
    const engine = new Engine();
    engine.define("FLAT_CODES", n => row ? [[101,102]] : [101,102]);
    engine.define("OBJ_CODES", n => row ? [[101,102]] : [101,102]);
    engine.define("COL_CODES", n => [[101],[102]]);
    const b = engine.openWorkbook(readFileSync("vectors.xlsx"), "vectors.xlsx");
    b.calculate(true);
    console.log(row ? "row" : "flat", b.get("A5:B6"),
        [5,8,11,14,17].flatMap(i => [b.get("E"+i),b.get("G"+i)]));
    writeFileSync(row ? "js-row.xlsx" : "js-flat.xlsx", b.save());
    engine.close();
}
