import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const [label,address,field] of [["block","B2:B4","Formula2"], ["finish","B3","Formula2"],
                                     ["times","B2:B3","Value2"], ["calc","B4","Formula2"]]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync("shift.xlsx"),"shift.xlsx");
    const target = book.application.get("Range",address);
    const original = target.get(field);
    console.log(label,original);
    target.set(field,original);
    book.calculate(true);
    console.log(book.get("B2:B8"));
    writeFileSync("node-"+label+".xlsx",book.save());
    engine.close();
}
