import { Engine } from "dnacalc";

const engine = new Engine();
const book = engine.newWorkbook();
book.set("A1", "=RAND()");
book.set("A2", "=RANDBETWEEN(1,1000000)");
book.set("A3", "=RANDARRAY(2)");
console.log(book.get("A1:A4"), engine.RAND());
engine.close();
