import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const receipts = ["24 Dec 2026", 200, 125];
const e = new Engine();
const b = e.openWorkbook(readFileSync("py-receipts.xlsx"), "py-receipts.xlsx");
for (let row = 2; row <= 4; row++) {
    const include = [2, 3, 4].map(i => Number(i <= row));
    const selected = e.FILTER(receipts, include);
    const direct = e.SUM(selected);
    const kept = e.SUM(Array.isArray(selected) ? selected : [selected]);
    const preview = e.formula("=SUM(FILTER(A2:A4,B2:B4))")
        .set("A2:A4", receipts).set("B2:B4", include);
    b.set("E" + row, direct).set("G" + row, kept);
    console.log(selected, direct, preview.value, b.get("F" + row), kept);
}
writeFileSync("js-receipts.xlsx", b.save());
e.close();
const verify = new Engine();
console.log(verify.openWorkbook(readFileSync("js-receipts.xlsx"), "js-receipts.xlsx").get("E2:G4"));
verify.close();
