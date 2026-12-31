import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
for (const name of ["missing", "division", "priced"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync(name + ".xlsx"),name + ".xlsx");
    book.calculate(true);
    const app = book.application;
    console.log(name, String(book.get("A3")), String(app.get("Range","A3").get("Value2")));
    app.get("Range","B2:B4").set("Value2",app.get("Range","A2:A4").get("Value2"));
    for (let i = 2; i <= 4; i++)
        app.get("Range","D"+i).set("Value2",app.get("Range","A"+i).get("Value2"));
    book.calculate(true);
    console.log(book.get("A5:D5"));
    writeFileSync("js-"+name+".xlsx",book.save());
    engine.close();
}
