import {Engine} from "dnacalc";
import {readFileSync,writeFileSync} from "node:fs";
for (const name of ['marked','visible','direct','flag']) {
  const engine = new Engine();
  const book = engine.openWorkbook(readFileSync(name+'.xlsx'),name+'.xlsx');
  book.calculate(true);
  console.log(name,book.get("C2:C4"));
  book.set("B2",90);
  book.calculate(true);
  console.log(name,book.get("C2:C4"));
  writeFileSync(name+"-node.xlsx",book.save());
  engine.close();
}
