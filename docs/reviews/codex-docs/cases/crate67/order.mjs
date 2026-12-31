import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const items = ["Milk", "Bread"];
const amounts = [[100, 150], [75, 0]];
const e = new Engine();
const b = e.openWorkbook(readFileSync("milk.xlsx"), "milk.xlsx");
for (const [name, second] of [["milk", false], ["both", true], ["again", false]]) {
    b.set("D3", second);
    b.calculate(true);
    const order = e.FILTER(items, [true, second]);
    const result = e.XLOOKUP(order, items, amounts);
    console.log(name, order, result, e.SUM(result), b.get("B5:B9"));
    console.log("each", items.slice(0, second ? 2 : 1)
        .reduce((sum, key) => sum + e.SUM(e.XLOOKUP(key, items, amounts)), 0));
    writeFileSync("js-"+name+".xlsx", b.save());
}
e.close();
