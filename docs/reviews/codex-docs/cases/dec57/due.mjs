import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const locale of ["de-DE", "en-GB"]) {
    const e = new Engine({locale});
    const file = locale + ".xlsx";
    const b = e.openWorkbook(readFileSync(file), file);
    b.calculate(true);
    for (let r = 2; r <= 13; r++) {
        const label = b.get("C" + r);
        console.log(locale, label, e.DATEVALUE(label), b.get("D" + r + ":G" + r),
                    e.SUMIF(b.get("A2:A13"), "<=" + label, b.get("B2:B13")));
    }
    writeFileSync("js-" + file, b.save());
    e.close();
}
