import {Engine,toSerial} from 'dnacalc';
import {readFileSync,writeFileSync} from 'node:fs';

const day = n => toSerial(new Date(2026,11,n,10));
const first = new Engine({now:day(23)});
const saved = first.newWorkbook();
saved.set("A1:B3",[["Today",null],["Due",new Date(2026,11,24)],["Due now",null]]);
saved.set("B1","=TODAY()").set("B3","=IF(B1>=B2,750,0)");
saved.application.get("Range","B1:B2").set("NumberFormat","dd-mmm");
console.log("Saved on",saved.get("B1"),"amount",saved.get("B3"));
writeFileSync("node-bill.xlsx",saved.save());
first.close();

for (const action of ["direct","heading","calculate"]) {
    const engine = new Engine({now:day(24)});
    const bill = engine.openWorkbook(readFileSync("node-bill.xlsx"),"node-bill.xlsx");
    if (action==="heading") console.log(bill.get("A1"));
    if (action==="calculate") bill.calculate();
    const app = bill.application;
    if (app.get("Calculation") !== -4105) throw Error("Expected automatic calculation");
    const date = app.get("Range","B1").get("Text");
    const payment = app.get("Range","B3");
    const amount = payment.get("Value2");
    console.log(action, date, amount, payment.get("Text"), bill.get("B3"), payment.get("Value2"));
    const summary = engine.newWorkbook();
    summary.set("A1:B1",[["Due now",amount]]);
    writeFileSync("js-"+action+".xlsx",summary.save());
    engine.close();
}
