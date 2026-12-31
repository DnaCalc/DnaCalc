import {Engine} from 'dnacalc';
import {writeFileSync} from 'node:fs';

for (const [tag,settings] of [["default",{}],["seven",{seed:7}],["eight",{seed:8}]]) {
    const engine = new Engine(settings);
    const book = engine.newWorkbook();
    book.set("A1:B1",[["Invoices",1000]]);
    book.set("A2:D2",[["Evaluate","Function","Formula","Cell"]]);
    const text = "=RANDBETWEEN(1,B1)";
    const app = book.application;
    const test = engine.formula(text).set("B1",1000);
    book.set("E1",text);
    const rows = [];
    for (let i=0;i<20;i++) {
        book.calculate(true);
        rows.push([app.call("Evaluate",text),engine.RANDBETWEEN(1,1000),test.value,book.get("E1")]);
    }
    book.set("A3:D22",rows);
    for (const c of "ABCD") book.set(c+"23",`=ROWS(UNIQUE(${c}3:${c}22))`);
    console.log(tag,rows[0],book.get("A23:D23"));
    writeFileSync("js-"+tag+".xlsx",book.save());
    engine.close();
}
