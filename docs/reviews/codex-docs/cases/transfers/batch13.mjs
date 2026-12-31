import {Engine} from "dnacalc";
import {readFileSync,writeFileSync} from "node:fs";

const engine = new Engine();
const book = engine.newWorkbook();
book.set("A1:D1",[["Incoming","One at a time","Both","Wrapped"]]);
book.set("A2:A3",["=5*100",75]);
for (const row of [2,3]) {
    const data = book.get(`A${row}:A${row}`);
    console.log(row,typeof data,data);
    book.set(`B${row}:B${row}`,data);
    book.set(`D${row}:D${row}`,[[data]]);
}
book.set("C2:C3",book.get("A2:A3"));
for (const c of "ABCD") book.set(c+"4",`=SUM(${c}2:${c}3)`);
console.log(book.get("A2:D4"));
writeFileSync("js-batches.xlsx",book.save());
engine.close();

const check = new Engine();
const again = check.openWorkbook(readFileSync("js-batches.xlsx"),"js-batches.xlsx");
again.calculate(true);
console.log(again.get("A2:D4"),again.formula("B2"));
check.close();
