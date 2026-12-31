import { PMT } from "dnacalc/functions";
import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const amount of [1200,1200.50,1201.50])
    console.log(amount, PMT(0,4,-amount), PMT(0,4,-amount).toFixed(2));

const engine = new Engine();
const book = engine.openWorkbook(readFileSync("python.xlsx"),"python.xlsx");
const quote = book.get("B4").toFixed(2);
book.set("B6", Number(quote));
console.log("Quote", quote, "Status", book.get("B8"));
writeFileSync("node.xlsx", book.save());
engine.close();
