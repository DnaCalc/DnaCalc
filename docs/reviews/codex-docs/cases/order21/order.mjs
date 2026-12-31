import { Engine } from "dnacalc";
import { XLOOKUP, ISBLANK, IF } from "dnacalc/functions";
import { readFileSync, writeFileSync } from "node:fs";

console.log("Guide", XLOOKUP("milk", ["bread", "milk"], [18.5, 21.99]));
const items = ["bread", "milk", "tea"], prices = [18.5, null, 0];
const e = new Engine();
const b = e.openWorkbook(readFileSync("py-order.xlsx"), "py-order.xlsx");
for (const row of [2, 3, 4, 5]) {
    const item = b.get("C" + row);
    const price = XLOOKUP(item, items, prices, 25);
    b.set("E" + row, 6 * IF(ISBLANK(price), 25, price));
    const f = e.formula(b.formula("G" + row));
    f.set("A2:A4", items).set("B2:B4", prices).set("C" + row, item).set("D" + row, 6);
    b.set("F" + row, f.value);
    const missing = XLOOKUP(item, items, ISBLANK(prices), false);
    b.set("H" + row, 6 * IF(missing, 25, price));
    console.log(item, price, ISBLANK(price), b.get("E" + row + ":H" + row));
}
const file = b.save();
writeFileSync("js-order.xlsx", file);
console.log("Saved", e.openWorkbook(file, "js-order.xlsx").get("E6:H6"));
e.close();
