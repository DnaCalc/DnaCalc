import {Engine} from "dnacalc";
import {readFileSync,writeFileSync} from "node:fs";
for (const name of ["North","South"]) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync(name+".xlsx"),name+".xlsx");
    const requested = book.application.get("Range","B2:B4");
    const visible = requested.call("SpecialCells",12);
    const constants = visible.call("SpecialCells",2);
    console.log(name,visible.get("Address"),constants.get("Address"));
    constants.call("ClearContents");
    book.calculate(true);
    console.log(book.get("A1:C6"));
    writeFileSync("node-"+name+".xlsx",book.save());
    engine.close();
}
