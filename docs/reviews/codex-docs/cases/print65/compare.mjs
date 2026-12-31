import { Engine } from "dnacalc";
import { ln } from "soft_x87";
import { readFileSync, writeFileSync } from "node:fs";
import assert from "node:assert/strict";

for (const processor of ["intel", "amd"]) {
    const engine = new Engine({processor, locale: "en-US"});
    const book = engine.openWorkbook(readFileSync("intel.xlsx"), "intel.xlsx");
    book.calculate(true);
    for (const [index, [x, call, value, label, result]] of book.get("A2:E6").entries()) {
        const text = book.application.get("Range", "C" + (index+2)).get("Text");
        if (call === "LN") assert.equal(value, ln(x, processor));
        assert.equal(value, engine[call](x));
        assert.equal(result, text === label ? "Match" : "Check");
        console.log(processor, call, x, value, text, label, result);
    }
    writeFileSync("js-" + processor + ".xlsx", book.save());
    engine.close();
}
