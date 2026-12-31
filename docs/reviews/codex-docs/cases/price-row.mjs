import { Engine } from "dnacalc";
import { HLOOKUP } from "dnacalc/functions";
import { readFileSync, writeFileSync } from "node:fs";

const prices = [[100, 200, 300], [500, 1000, 1500]];
const engine = new Engine();
const book = engine.newWorkbook().set("A1:C2", prices);
let row = 4;
for (const [last, suffix] of [
    [[], ""], [[undefined], ","], [[false], ",FALSE"], [[true], ",TRUE"]
]) {
    book.set(`A${row}`, HLOOKUP(250, prices, 2, ...last));
    book.set(`B${row}`, `=HLOOKUP(250,A1:C2,2${suffix})`);
    row++;
}
writeFileSync("node.xlsx", book.save());
engine.close();
const check = new Engine();
console.log(check.openWorkbook(readFileSync("node.xlsx"), "node.xlsx").get("A4:B7").map(row => row.map(String)));
check.close();
