import {Engine} from "dnacalc";
import {writeFileSync} from "node:fs";

const engine = new Engine();
const book = engine.newWorkbook();
book.set("A1:A4",["As of","Offer ends","Charge","Quantity"]);
book.set("B1","=NOW()").set("B4",1).set("B3","=IF(B1<=B2,50,75)*B4");
book.calculate(true);
const start = book.get("B1");
book.set("B2",start+1/86400);
function show(stage) {
    console.log(stage,"seconds",((book.get("B1")-start)*86400).toFixed(3),"charge",book.get("B3"));
}
show("start");
await new Promise(resolve=>setTimeout(resolve,2000));
console.log("expired",engine.NOW()>book.get("B2"),engine.formula("=NOW()").value>book.get("B2"));
book.set("B4",2);
show("edit");
book.application.call("CalculateFull");
show("application");
writeFileSync("js-application.xlsx",book.save());
book.calculate(true);
show("workbook");
writeFileSync("js-workbook.xlsx",book.save());
engine.close();
