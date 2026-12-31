import { Engine, Cells, CellError } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const e = new Engine();
const b = e.openWorkbook(readFileSync("py-branches.xlsx"), "py-branches.xlsx");
for (const [row, extra] of [[2, 0], [3, CellError.NA]]) {
    const sales = [100, -25, extra, 200, -35, 120];
    b.set("C" + row, e.AGGREGATE(9, 6, sales));
    b.set("D" + row, e.AGGREGATE(9, 6, new Cells(sales)));
    b.set("F" + row, e.AGGREGATE(14, 6, sales, 1));
    console.log(b.get("C" + row + ":G" + row)[0].map(String));
}
writeFileSync("js-branches.xlsx", b.save());
e.close();
