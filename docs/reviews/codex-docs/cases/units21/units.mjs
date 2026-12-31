import { Engine } from "dnacalc";
import { writeFileSync } from "node:fs";

const engine = new Engine();
const expr = "=SUM(A1:A3)*B1";
const total = engine.formula(expr).set("A1:A3", [1, 2, 3]).set("B1", 10);
console.log("Guide", total.value, total.reads.join());
const book = engine.newWorkbook();
book.set("A1:A3", [1, 2, 3]).set("B1", 10).set("B2", expr);
for (const value of ["=3*5", 15]) {
    total.set("A3", value);
    book.set("A3", value);
    console.log(value, total.value, book.get("B2"), total.problems);
    if (value === "=3*5") {
        book.set("B3", total.value).set("C2:C3", ["Worksheet", "Preview"]);
        const file = book.save();
        writeFileSync("js-units.xlsx", file);
        console.log("Saved", engine.openWorkbook(file, "js-units.xlsx").get("B2:B3"));
    }
}
engine.close();
