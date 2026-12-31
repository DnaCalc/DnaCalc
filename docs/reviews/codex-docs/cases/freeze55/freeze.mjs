import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const e = new Engine({locale: "en-GB"});
const b = e.openWorkbook(readFileSync("bank.xlsx"),"bank.xlsx");
b.calculate(true);
const dates = b.application.get("Range","C2:C4");
console.log(dates.get("Value2"),b.get("E5"));
dates.set("Value2",dates.get("Value2"));
b.calculate(true);
console.log(dates.get("Value2"),b.get("E5"));
writeFileSync("node.xlsx",b.save());
e.close();
